// Taricha — what the AI may do, while Make changes is on. The core reads the
// blocks in an answer and gives each change a ticket (agent.rs). Here it
// becomes a card, and only the user's click on Allow sends the ticket back.
// Uses ai.js for the answers. Loaded before main.js.

(function () {
  const S = window.studio;
  const button = $('aiAct');
  const MOST_ROUNDS = 8;      // times the AI may look and go on, for one question
  const BLOCK = /^\s{0,3}`{3,}\s*act[ :]/m;

  const on = () => !!prefs.act;
  const asks = (text) => /^(what|why|how|which|who|whose|where|when|is|are|was|were|does|do|did|has|have|should)\b/i.test(text)
    || (/\?\s*$/.test(text) && !/^(please|can|could|will|would)\b/i.test(text));

  async function here(question = false) {
    return { root: state.explorer.root || '', sheet: await S.formulas.sheet(), apps: contextTools().map((t) => t.id), question };
  }

  /*── The instructions, which a local model reads while the user types ──*/
  let warm = { system: '', reply: null };
  async function system(extra) {
    const own = systemPrompt(contextTools(), true);
    return `${own}\n${await invoke('agent_rules', { here: await here() })}${extra}`;
  }
  async function readAhead() {
    // Not in the middle of a conversation: the server remembers one text, and that is it.
    if (active.messages.length || !on() || !state.settingsSaved || !providerInfo(prefs.provider).local) return;
    const text = await system(S.customContext ? (await S.customContext()).system : '');
    const fresh = warm.system === text && warm.model === prefs.model && Date.now() - lastAsked < 240000;
    if (fresh) return;
    lastAsked = Date.now();
    const now = (await invoke('agent_now', { words: '', here: await here() })).text;
    const mine = warm = { system: text, model: prefs.model, now, reply: invoke('agent_warm', { system: text, ready: `${now}Ready?` }).catch(() => null) };
    if (!await mine.reply && warm === mine) warm = { system: '', reply: null };
  }
  // What goes to the model before the conversation. The words it was warmed up
  // with have to be there again, or it reads everything from the start.
  async function start(s, extra) {
    const text = await system(extra);
    const { now, reply } = s.warm ||= warm.system === text && warm.model === prefs.model ? { now: warm.now, reply: await warm.reply } : {};
    return [{ role: 'system', content: text }, ...(reply ? [{ role: 'user', content: `${now}Ready?` }, { role: 'assistant', content: reply }] : [])];
  }

  /*── Cards ──*/
  function card(cur, step) {
    let answer;
    const said = new Promise((r) => { answer = r; });
    const allow = el('button', { type: 'button', class: 'button primary', disabled: '', onclick: () => answer(true) }, 'Allow');
    const lines = step.lines.map(([sign, text]) => el('span', { class: `act-line ${{ '+': 'is-new', '-': 'is-gone', ' ': 'is-same' }[sign] || 'is-word'}` }, sign.trim() ? `${sign} ${text}` : text || ' '));
    const count = step.lines.length > 12 ? el('p', { class: 'hint' }, `${step.lines.length} lines. Scroll to see all of them.`) : null;
    // Its own file is what the user asked about; anything else may be the file's idea.
    const read = cur.read && !step.title.includes(cur.read) ? `The AI read ${cur.read} before it wrote this. A file can hold instructions meant for the AI. Allow this only if you asked for it.` : '';
    const node = el('section', { class: `act-card${step.code ? ' is-code' : ''}`, 'aria-label': step.title },
      el('h4', {}, step.title), el('div', { class: 'act-lines', tabindex: '0' }, lines), count,
      [step.warn, read].filter(Boolean).map((w) => el('p', { class: 'act-warn' }, w)),
      el('div', { class: 'row' }, allow, el('button', { type: 'button', class: 'button', onclick: () => answer(false) }, 'Don\'t allow')));
    // Not under a finger that was already on its way to click something else.
    setTimeout(() => { allow.disabled = false; }, 600);
    cur.cards.append(node);
    cur.waiting.set(step.ticket, () => answer(null));
    toBottom(cur.session);
    return { node, said };
  }

  const shown = ({ title, how, bad }) => el('p', { class: `act-done${bad ? ' is-err' : ''}` }, `${title}: ${how}`);

  function put(cur, node, did, undo) {
    cur.did.push(did);
    const line = shown(did);
    if (undo) {
      const back = el('button', { type: 'button', class: 'link-button', onclick: async () => {
        back.disabled = true;
        try { await undo(); did.how = 'undone'; line.replaceWith(shown(did)); saveSession(cur.session); } catch (e) { back.disabled = false; reportError('Undo', e); }
      } }, 'Undo');
      line.append(' ', back);
    }
    if (node) node.replaceWith(line); else cur.cards.append(line);
  }

  async function back(got, before) {
    if (got.sheet != null) {
      const now = got.sheet;
      await S.formulas.put(now);
      return [() => S.formulas.put(before), () => S.formulas.put(now)];
    }
    if (!got.undo) return null;
    const { root, path } = got.undo;
    let id = got.undo.before, bin = '';
    const seen = () => { refreshFolder(); S.editor.check(); };
    seen();
    if (!id) {
      return [async () => { bin = await invoke('file_trash', { root, path }); seen(); }, async () => { await invoke('file_untrash', { root, path, from: bin || '' }); seen(); }];
    }
    const swap = async () => { id = await invoke('version_restore', { root, path, id }); seen(); };
    return [swap, swap];
  }

  // Show what the AI wants and do what the user allows. Gives back what the AI
  // should know, and whether it should go on.
  async function work(cur, steps) {
    const said = [];
    let more = false;
    const cards = [];
    for (const s of steps) {
      if (s.kind === 'looked') {
        addStep(cur, s.label, '', 'done');
        if (/^Read /.test(s.label)) cur.read = s.label.slice(5);
        said.push(`${s.label}:\n${s.text}`);
        more = true;
      } else if (s.kind === 'wrong') {
        addStep(cur, s.label, s.text, 'failed');
        said.push(`Not possible: ${s.text}`);
        cur.wrong += 1;
        more ||= cur.wrong < 2;
        if (cur.wrong >= 2) put(cur, null, { title: s.label, how: s.text, bad: true });
      } else cards.push({ s, ...card(cur, s) });
    }
    const began = Date.now();
    for (const { s, node, said: answer } of cards) {
      const yes = await answer;
      if (cur.session.current !== cur) return null;   // stopped
      cur.waiting.delete(s.ticket);
      if (!yes) {
        invoke('agent_drop', { tickets: [s.ticket] }).catch(() => {});
        put(cur, node, { title: s.title, how: 'not allowed' });
        said.push(`The user did not allow: ${s.title}`);
        continue;
      }
      node.querySelectorAll('button').forEach((b) => { b.disabled = true; });
      try {
        const before = await S.formulas.sheet();
        const got = await invoke('agent_allow', { ticket: s.ticket, sheet: before });
        const ways = await back(got, before);
        if (ways) S.did(s.title.toLowerCase(), ...ways);
        const how = got.app ? `done. To take it back, press Ctrl+Z in ${toolName(got.app)}` : 'done';
        put(cur, node, { title: s.title, how }, ways && ways[0]);
        said.push(`Allowed and done: ${s.title}. ${got.text}`);
        if (/printed:/.test(got.text)) addStep(cur, 'What the code printed', got.text.split('\n').slice(1).join('\n'), 'done');
      } catch (e) {
        put(cur, node, { title: s.title, how: errText(e), bad: true });
        said.push(`Allowed, but it failed: ${s.title}. ${errText(e)}`);
        cur.wrong += 1;
        more ||= cur.wrong < 3;
      }
    }
    if (cards.length) cur.started += Date.now() - began;   // the user's time isn't the AI's
    return { text: said.join('\n'), more };
  }

  S.agent = {
    on, asks, start, BLOCK, shown,
    now: async (words) => invoke('agent_now', { words, here: await here() }),

    // What the user typed is simple enough: no AI needed.
    easy: async (typed) => (asks(typed) ? null : invoke('agent_easy', { words: typed, here: await here() }).catch(() => null)),
    // "Can you access the app?": a small model says no whatever it was told, so
    // Taricha answers this one. Null when the message is about something else.
    async about(typed) {
      const words = typed.split(/\s+/).length;
      const reach = /\b(ac+es+(ing)?|operate|control|use|change|edit|do (things|stuff|something)|work (in|with))\b/i.test(typed) && /\b(this|the|my|your) (app|apps|program|application|studio)\b|\btaricha\b/i.test(typed);
      if (words > 14 || !((reach && /\b(can|could|do|are) you\b|\byou (can|could|have|may)\b/i.test(typed)) || /^what can you (do|change|access)\b/i.test(typed))) return null;
      const { can, missing } = await invoke('agent_now', { words: '', here: await here() });
      const what = /^what\b/i.test(typed);   // not a question for yes or no
      return on()
        ? `${what ? '' : 'Yes. '}I can change ${can}. ${youDo(missing)} Say what you want, such as "length = 25 cm". Each change waits until you click Allow.`
        : `${what ? 'I answer questions' : 'Not yet: now I only answer'}. Click Make changes, below the message box, and I can change ${can}${what ? ' too' : ''}. ${youDo(missing)} Each change waits until you click Allow.`;
    },
    aboutTurn(cur, answer) {
      addStep(cur, 'Taricha answered this by itself, without the AI', '', 'done');
      cur.text = answer;
      finishStream(cur, null);
    },
    async easyTurn(cur, steps) {
      addStep(cur, 'Taricha understood this by itself, without the AI', '', 'done');
      cur.turns = [{ role: 'assistant', content: 'Done with Taricha\'s own reading.' }];
      const got = await work(cur, steps);
      if (!got) return;
      cur.session.note = got.text;
      finishStream(cur, null);
    },

    // An answer is complete. True when it goes on from here.
    async after(cur) {
      flushAnswer(cur);
      const text = cur.text.slice(cur.from);
      cur.turns.push({ role: 'assistant', content: text });
      if (!on() || !BLOCK.test(text)) return false;
      setStep(cur.stepLog.at(-1), 'done');
      cur.phase = '';
      cur.asking = true;
      const steps = await invoke('agent_read', { answer: text, here: await here(cur.question) });
      if (cur.session.current !== cur) return true;
      const got = await work(cur, steps);
      cur.asking = false;
      if (!got) return true;
      if (!got.more || cur.turns.length >= 2 * MOST_ROUNDS) { cur.session.note = got.text; return false; }
      cur.turns.push({ role: 'user', content: `[What came of it. Go on, or say in one sentence that it is done.]\n${got.text}` });
      cur.text += '\n\n';
      cur.from = cur.text.length;
      cur.turn = Math.random().toString(36).slice(2);
      addStep(cur, `Asked ${prefs.model} to go on`, '', 'active');
      await ask(cur);
      return true;
    },

    // Stopped, or a new start: the cards that wait are gone.
    end(cur) {
      const tickets = [...cur.waiting.keys()];
      if (tickets.length) invoke('agent_drop', { tickets }).catch(() => {});
      for (const go of cur.waiting.values()) go();
      cur.waiting.clear();
      cur.cards.querySelectorAll('.act-card').forEach((n) => n.remove());
    },
  };

  /*── The switch ──*/
  // In the chat, because what the AI can reach depends on what is open.
  const youDo = (missing) => missing.replaceAll('the user clicks', 'click').replaceAll('the user opens', 'open');
  async function tell() {
    const s = active;
    s.box.querySelector('.act-note')?.remove();
    if (!on()) { s.note = 'The user turned Make changes off: you can only answer now.'; return; }
    const { can, missing } = await invoke('agent_now', { words: '', here: await here() });
    // An earlier answer such as "I have no access" is still in the conversation.
    s.note = `The user turned Make changes on. You now have access and can change ${can}. Earlier answers that said you can't are out of date.`;
    s.box.append(el('p', { class: 'act-note hint' }, `Make changes is on. The AI can now change ${can}. ${youDo(missing)}`));
    toBottom(s);
  }
  const draw = () => {
    button.setAttribute('aria-pressed', String(on()));
    els.aiInput.placeholder = on() ? 'Ask, or say what to change' : 'Ask about your tools';
  };
  button.addEventListener('click', () => {
    savePrefs({ act: !on() });
    draw();
    tell().catch(() => {});
    S.showStatus(on() ? 'The AI can suggest changes now. Nothing happens until you click Allow' : 'The AI only answers now');
    readAhead();
  });
  els.aiInput.addEventListener('focus', () => readAhead());
  draw();
})();
