// Taricha — AI customizations: skills, rules (instructions),
// prompts, chat modes and plugins. Finding, reading and saving them happens in
// the Rust core (custom_* commands); they are Markdown text that goes to the
// model, never code. Uses helpers from state.js: $, el, redraw, invoke, errText,
// state, prefs, savePrefs, showStatus, addLocalLog.

(function () {
  const KIND_LABEL = { skill: 'Skill', instructions: 'Rule', prompt: 'Prompt', mode: 'Mode' };
  const BUDGET = 40000;           // most characters of customization text per message
  const SOURCE_ORDER = ['Taricha', 'Project', 'Plugins', 'Claude Code', 'VS Code', 'Cursor'];

  const cs = {
    items: [],
    plugins: [],
    openPlugins: new Set(),      // plugin ids whose parts are listed
    loaded: false,
    loading: false,
    error: '',
    kind: 'all',
    query: '',
    on: new Set(Array.isArray(prefs.customOn) ? prefs.customOn : []),
    bodies: new Map(),           // id -> text
    shown: new Map(),            // id whose text is expanded in the list -> why it can't be read
  };

  const project = () => state.explorer.root || prefs.folder || null;
  const usable = (i) => i.kind !== 'prompt';
  // A plugin can come from any folder, also a downloaded one: its prompts run only while it is on.
  const runs = (i) => i.kind === 'prompt' && (!i.plugin || cs.on.has(i.id));
  const slug = (s) => s.toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');

  function save() { savePrefs({ customOn: [...cs.on] }); }

  /*── Loading ──*/
  let looking = null;            // the look that is under way
  async function load(refresh = false) {
    while (looking) await looking;
    looking = look(refresh).finally(() => { looking = null; });
    return looking;
  }
  // For what needs the list: wait for the look under way, else start one.
  async function ready() {
    if (looking) await looking;
    if (!cs.loaded) await load();
  }
  async function look(refresh) {
    cs.loading = true;
    render();
    try {
      const folder = project();
      const found = await invoke('custom_list', { project: folder, refresh });
      cs.items = found.items || [];
      cs.at = found.at || 0;
      cs.plugins = found.plugins || [];
      if (refresh && cs.kind === 'plugin') showStatus(`Found ${cs.plugins.length} plugin${cs.plugins.length === 1 ? '' : 's'} on this computer.`);
      cs.error = '';
      cs.loaded = folder === project();   // else another folder was opened meanwhile
      if (refresh) cs.bodies.clear();
      // Forget switches for items that are gone, but only after a full scan.
      if (cs.loaded) {
        const ids = new Set(cs.items.map((i) => i.id));
        for (const id of [...cs.on]) if (!ids.has(id)) cs.on.delete(id);
        save();
      }
    } catch (e) {
      cs.error = errText(e);
    }
    cs.loading = false;
    render();
  }

  async function body(id) {
    if (cs.bodies.has(id)) return cs.bodies.get(id);
    const text = await invoke('custom_read', { project: project(), id });
    cs.bodies.set(id, text);
    return text;
  }

  /*── What the chosen model can take ──*/

  // No server reports a model's context size, so estimate it from the name
  // ("…-32k", known online families) and where it runs. Tokens ≈ bytes / 4.
  function modelContext() {
    const model = String(prefs.model || '');
    if (!model || !state.settingsSaved) return null;
    const m = model.toLowerCase();
    const named = m.match(/(\d{2,4})k\b/);
    if (named && +named[1] >= 8) return { tokens: +named[1] * 1024, guess: false };
    const local = providerInfo(prefs.provider).local;
    if (local) return { tokens: 8192, guess: true };
    const families = [[/claude/, 200000], [/gemini/, 1000000], [/gpt-4\.1|gpt-5|o3|o4/, 200000], [/gpt-4o|gpt-4-turbo|grok|mistral-large|llama-3\.[1-9]|llama-4|qwen/, 128000], [/deepseek/, 64000], [/gpt-3\.5/, 16000]];
    for (const [re, n] of families) if (re.test(m)) return { tokens: n, guess: false };
    return { tokens: 32000, guess: true };
  }
  const tokensOf = (bytes) => Math.round(bytes / 4);
  const fmtTokens = (n) => n >= 1000 ? `${Math.round(n / 100) / 10}K` : String(n);

  // How much customization text a message may carry: half the model's
  // context at most, so the chat itself still fits.
  function budget() {
    const ctx = modelContext();
    return ctx ? Math.min(BUDGET, ctx.tokens * 2) : BUDGET;
  }

  /*── Used by sendAIMessage (state.js) ──*/

  // The system-message text for everything that is on: rules and modes first,
  // then skills; past the budget an item goes in as its description only.
  async function customContext() {
    if (!cs.on.size) return { system: '', names: [], partial: [] };
    await ready();
    const room = budget();
    const items = cs.items.filter((i) => cs.on.has(i.id) && usable(i))
      .sort((a, b) => (a.kind === 'skill') - (b.kind === 'skill'));
    const parts = [];
    const names = [];
    const partial = [];
    let used = 0;
    for (const i of items) {
      let text = '';
      try { text = (await body(i.id)).trim(); } catch { continue; }
      const head = i.kind === 'skill'
        ? `## Skill: ${i.name}\nUse it when: ${i.description || 'it fits the request'}`
        : `## ${i.kind === 'mode' ? 'Chat mode' : 'Rules'}: ${i.name} (${i.source})`;
      if (used + text.length > room) {
        parts.push(`${head}\n(Too long to include in full.)`);
        partial.push(i.name);
      } else {
        parts.push(`${head}\n\n${text}`);
        used += text.length;
      }
      names.push(i.name);
    }
    if (!parts.length) return { system: '', names: [], partial: [] };
    const system = '\n\nThe user turned on these customizations. Follow the rules; apply a skill only when the request fits it.\n\n'
      + parts.join('\n\n');
    return { system, names, partial };
  }

  // "/name rest" → the prompt's text with the rest appended (or filled in for $ARGUMENTS).
  async function expandPrompt(text) {
    const m = text.match(/^\/([\w.-]+)\s*([\s\S]*)$/);
    if (!m) return null;
    await ready();
    const want = slug(m[1]);
    const item = cs.items.find((i) => runs(i) && slug(i.name) === want);
    if (!item) {
      const off = cs.items.find((i) => i.kind === 'prompt' && slug(i.name) === want);
      if (off) showStatus(`/${m[1]} belongs to the plugin ${off.plugin}, which is off. Turn it on in Customize, under Plugins`, true);
      return null;
    }
    let t;
    try { t = (await body(item.id)).trim(); } catch (e) { showStatus(`Couldn't read /${item.name}: ${errText(e)}`, true); return null; }
    const rest = m[2].trim();
    t = /\$ARGUMENTS|\{\{input\}\}/.test(t) ? t.replace(/\$ARGUMENTS|\{\{input\}\}/g, rest) : (rest ? `${t}\n\n${rest}` : t);
    return { name: item.name, text: t };
  }

  /*── Sheet ──*/
  function setOpen(open) {
    $('customize').hidden = !open;
    $('aiMessages').hidden = open;
    $('aiCustomize').setAttribute('aria-expanded', String(open));
    if (open) {
      if (!cs.loaded) ready(); else render();
      // The list is there at once; an old one is looked up again meanwhile.
      if (cs.loaded && !looking && Date.now() / 1000 - cs.at > 1800) load(true);
      $('customSearch').focus();
    } else {
      $('aiCustomize').focus();
    }
  }

  function matches(i) {
    const q = cs.query.trim().toLowerCase();
    if (q && !`${i.name} ${i.description} ${i.source} ${i.plugin || ''}`.toLowerCase().includes(q)) return false;
    if (cs.kind === 'all') return true;
    if (cs.kind === 'plugin') return Boolean(i.plugin);
    if (cs.kind === 'instructions') return i.kind === 'instructions' || i.kind === 'mode';
    return i.kind === cs.kind;
  }

  function toggle(id, on) {
    if (on) cs.on.add(id); else cs.on.delete(id);
    save();
    render();
  }

  function itemRow(i) {
    const isOn = cs.on.has(i.id);
    const open = cs.shown.has(i.id);
    const control = usable(i)
      ? el('input', { type: 'checkbox', checked: isOn, 'data-key': `${i.id} on`, 'aria-label': `Use ${i.name}`, onchange: (e) => toggle(i.id, e.target.checked) })
      : el('button', {
        type: 'button', class: 'slash', disabled: !runs(i), title: runs(i) ? `Put /${slug(i.name)} in the message box` : `Turn on the plugin ${i.plugin} to use it`,
        onclick: () => { setOpen(false); choose(i); },
      }, `/${slug(i.name)}`);
    const meta = [KIND_LABEL[i.kind], cs.kind === 'plugin' ? '' : (i.plugin ? `${i.plugin} plugin` : i.source), i.scope === 'project' ? 'this folder' : ''].filter(Boolean).join(', ');
    const actions = [
      el('button', { type: 'button', class: 'text-button', 'data-key': `${i.id} text`, 'aria-expanded': String(open), onclick: () => showBody(i) }, open ? 'Hide text' : 'Show text'),
    ];
    if (i.removable) actions.push(el('button', { type: 'button', class: 'text-button danger-text', onclick: () => remove(i) }, 'Remove'));
    const textBox = open ? el('pre', { class: 'custom-body' }, cs.bodies.get(i.id) ?? (cs.shown.get(i.id) || 'Loading…')) : null;
    return el('li', { class: 'custom-item' + (isOn ? ' is-on' : '') },
      el('div', { class: 'custom-line' },
        usable(i) ? el('label', { class: 'custom-name' }, control, el('span', {}, i.name)) : el('span', { class: 'custom-name' }, control),
        el('span', { class: 'custom-meta' }, meta)),
      i.description ? el('p', { class: 'custom-desc', title: i.description }, i.description) : null,
      el('div', { class: 'custom-actions' }, actions),
      textBox);
  }

  async function showBody(i) {
    if (cs.shown.has(i.id)) { cs.shown.delete(i.id); render(); return; }
    cs.shown.set(i.id, '');
    render();
    // Not among the texts: those go to the model.
    try { await body(i.id); } catch (e) { if (cs.shown.has(i.id)) cs.shown.set(i.id, `Couldn't read it: ${errText(e)}`); }
    render();
  }

  async function remove(i) {
    if (!window.confirm(`Remove ${i.name}? Its file is deleted from Taricha's folder.`)) return;
    try {
      await invoke('custom_remove', { id: i.id });
      cs.on.delete(i.id);
      addLocalLog('AI', `removed the ${KIND_LABEL[i.kind].toLowerCase()} ${i.name}`, 'ok');
      await load();
    } catch (e) { showStatus(errText(e), true); }
  }

  function group(title, items, extra) {
    return el('section', { class: 'custom-group' },
      el('div', { class: 'custom-group-head' }, el('h4', {}, title), extra || null, el('span', { class: 'view-count' }, String(items.length))),
      el('ul', { class: 'custom-ul' }, items.map(itemRow)));
  }

  /*── Plugins ──*/

  // Whether a plugin works with the chosen model, and why not.
  function compat(p, parts) {
    const text = parts.filter(usable);
    const programs = [p.has_mcp && 'an MCP server', p.has_lsp && 'a language server', p.has_hooks && 'hooks', p.has_agents && 'agents', p.has_scripts && 'scripts'].filter(Boolean);
    const runs = programs.length ? `${list(programs)} ${programs.length === 1 && !programs[0].endsWith('s') ? "doesn't" : "don't"} run here` : '';
    if (!text.length && !parts.length) {
      return { level: 'no', label: "Won't work", note: programs.length ? `It only adds ${list(programs)}, which ${programs.length === 1 && !programs[0].endsWith('s') ? 'needs' : 'need'} a program Taricha doesn't run.` : 'It has no skills, prompts or rules.' };
    }
    const ctx = modelContext();
    const tokens = tokensOf(text.reduce((n, i) => n + (i.size || 0), 0));
    const model = prefs.model;
    if (!ctx) return { level: 'unknown', label: 'Choose a model', note: `About ${fmtTokens(tokens)} tokens. Choose a model to check it.` + (runs ? ` Its ${runs.replace(/^an? /, '')}.` : '') };
    const room = tokensOf(budget());
    const ctxNote = `a message to ${model} carries about ${fmtTokens(room)} (its context is about ${fmtTokens(ctx.tokens)}${ctx.guess ? ', estimated' : ''})`;
    if (tokens > room) {
      return { level: 'partial', label: 'Too large', note: `About ${fmtTokens(tokens)} tokens; ${ctxNote}, so only descriptions are sent.` + (runs ? ` Its ${runs.replace(/^an? /, '')}.` : '') };
    }
    if (programs.length) {
      return { level: 'partial', label: 'Partly', note: `${count(parts)} work with ${model}; ${runs}.` };
    }
    return { level: 'ok', label: 'Works', note: `Works with ${model}: about ${fmtTokens(tokens)} of the ${fmtTokens(room)} tokens a message can carry.` };
  }
  function list(xs) { return xs.length < 2 ? xs.join('') : `${xs.slice(0, -1).join(', ')} and ${xs.at(-1)}`; }
  function count(parts) {
    const n = (k) => parts.filter((i) => i.kind === k).length;
    const bits = [[n('skill'), 'skill'], [n('prompt'), 'prompt'], [n('instructions') + n('mode'), 'rule']]
      .filter(([c]) => c).map(([c, w]) => `${c} ${w}${c > 1 ? 's' : ''}`);
    return bits.length ? list(bits) : 'nothing';
  }

  function setPluginOn(parts, on) {
    for (const i of parts) { if (on) cs.on.add(i.id); else cs.on.delete(i.id); }
    save();
    render();
  }

  function pluginCard({ p, parts, c }) {
    const onCount = parts.filter((i) => cs.on.has(i.id)).length;
    const open = cs.openPlugins.has(p.id);
    const box = el('input', {
      type: 'checkbox', checked: parts.length > 0 && onCount === parts.length, disabled: !parts.length, 'data-key': `${p.id} plugin on`,
      'aria-label': `Use ${p.name}`, onchange: (e) => setPluginOn(parts, e.target.checked),
    });
    box.indeterminate = onCount > 0 && onCount < parts.length;
    const actions = [];
    if (parts.length) {
      actions.push(el('button', {
        type: 'button', class: 'text-button', 'data-key': `${p.id} parts`, 'aria-expanded': String(open),
        onclick: () => { if (open) cs.openPlugins.delete(p.id); else cs.openPlugins.add(p.id); render(); },
      }, open ? 'Hide parts' : `Show ${count(parts)}`));
    }
    if (p.removable) actions.push(el('button', { type: 'button', class: 'text-button danger-text', onclick: () => removePlugin(p, parts) }, 'Remove'));
    return el('li', { class: 'custom-item plugin-card' + (onCount ? ' is-on' : '') + (c.level === 'no' ? ' is-off' : '') },
      el('div', { class: 'custom-line' },
        el('label', { class: 'custom-name' }, box, el('span', {}, p.name)),
        p.version ? el('span', { class: 'custom-meta' }, `v${p.version}`) : null,
        el('span', { class: `compat compat-${c.level}` }, c.label)),
      p.description ? el('p', { class: 'custom-desc', title: p.description }, p.description) : null,
      el('p', { class: 'compat-note' }, c.note),
      actions.length ? el('div', { class: 'custom-actions' }, actions) : null,
      open ? el('ul', { class: 'custom-ul plugin-parts' }, parts.map(itemRow)) : null);
  }

  async function removePlugin(p, parts) {
    if (!window.confirm(`Remove the ${p.name} plugin? Taricha's copy of it is deleted.`)) return;
    try {
      await invoke('custom_remove', { id: p.id });
      for (const i of parts) cs.on.delete(i.id);
      addLocalLog('AI', `removed the ${p.name} plugin`, 'ok');
      await load();
    } catch (e) { showStatus(errText(e), true); }
  }

  function renderPlugins(listEl) {
    const q = cs.query.trim().toLowerCase();
    const plugins = cs.plugins.filter((p) => !q || `${p.name} ${p.description}`.toLowerCase().includes(q));
    const order = { ok: 0, partial: 1, unknown: 1, no: 2 };
    const withCompat = plugins.map((p) => ({ p, parts: cs.items.filter((i) => i.plugin === p.name) }))
      .map((x) => ({ ...x, c: compat(x.p, x.parts), on: x.parts.some((i) => cs.on.has(i.id)) }));
    withCompat.sort((a, b) => (b.on - a.on) || (order[a.c.level] - order[b.c.level]) || a.p.name.localeCompare(b.p.name));
    const head = el('div', { class: 'custom-group-head plugin-head' },
      el('h4', {}, cs.loading ? 'Scanning this computer…' : `${plugins.length} plugin${plugins.length === 1 ? '' : 's'} on this computer`),
      el('button', { type: 'button', class: 'text-button', disabled: cs.loading, onclick: () => load(true) }, 'Scan again'));
    if (!plugins.length) {
      listEl.replaceChildren(head, el('div', { class: 'empty' },
        el('p', { class: 'empty-title' }, cs.plugins.length ? 'Nothing matches' : 'No plugins found'),
        el('p', {}, cs.plugins.length ? 'Try another word.' : 'The scan looks in your plugin folders and in Desktop, Documents, Downloads and project folders. Add one by its folder with Add plugin.')));
      return;
    }
    const scroll = listEl.scrollTop;
    redraw(listEl, [head, el('ul', { class: 'custom-ul' }, withCompat.map(pluginCard))]);
    listEl.scrollTop = scroll;
  }

  function render() {
    renderChips();
    const count = cs.items.filter((i) => cs.on.has(i.id)).length;
    $('customCount').textContent = count ? `${count} on` : '';
    for (const b of $('customKinds').querySelectorAll('[role=radio]')) b.setAttribute('aria-checked', String(b.dataset.kind === cs.kind));
    $('customRefresh').disabled = cs.loading;
    if ($('customize').hidden) return;
    const list = $('customList');
    if (cs.loading && !cs.loaded) { list.replaceChildren(el('p', { class: 'hint custom-pad' }, 'Looking for skills, rules and prompts on this computer…')); return; }
    if (cs.error) {
      list.replaceChildren(el('p', { class: 'inline-error custom-pad' }, `Couldn't look for customizations: ${cs.error}`));
      return;
    }
    if (cs.kind === 'plugin') { renderPlugins(list); return; }
    const shown = cs.items.filter(matches);
    if (!shown.length) {
      list.replaceChildren(el('div', { class: 'empty' },
        el('p', { class: 'empty-title' }, cs.items.length ? 'Nothing matches' : 'No customizations yet'),
        el('p', {}, cs.items.length
          ? 'Try another word, or show All.'
          : 'Make a skill with New skill, add a plugin folder, or open a project that has AGENTS.md, .github/copilot-instructions.md or .cursor/rules.')));
      return;
    }
    const groups = [];
    const onItems = shown.filter((i) => cs.on.has(i.id));
    if (onItems.length) groups.push(group('On in your chats', onItems));
    const rest = shown.filter((i) => !cs.on.has(i.id));
    const sources = [...new Set(rest.map((i) => i.source))].sort((a, b) => SOURCE_ORDER.indexOf(a) - SOURCE_ORDER.indexOf(b));
    for (const src of sources) groups.push(group(src, rest.filter((i) => i.source === src)));
    const scroll = list.scrollTop;
    redraw(list, groups);
    list.scrollTop = scroll;
  }

  // Chips above the chat: what is on, each with a quick way to turn it off.
  function renderChips() {
    const on = cs.items.filter((i) => cs.on.has(i.id) && usable(i));
    const box = $('customChips');
    box.hidden = !on.length;
    box.replaceChildren(...on.map((i) => el('span', { class: 'chip custom-chip', title: `${KIND_LABEL[i.kind]} from ${i.plugin ? `the ${i.plugin} plugin` : i.source}` },
      `${KIND_LABEL[i.kind]}: ${i.name}`,
      el('button', { type: 'button', class: 'chip-x', 'aria-label': `Turn off ${i.name}`, onclick: () => toggle(i.id, false) }, '×'))));
  }

  /*── New skill / rule / prompt, and plugins ──*/
  function showForm(which) {
    const forms = { custom: [$('customForm'), $('customNew')], plugin: [$('customPluginForm'), $('customPluginOpen')] };
    for (const [k, [form, btn]] of Object.entries(forms)) {
      form.hidden = k !== which;
      btn.setAttribute('aria-expanded', String(k === which));
    }
    if (which === 'custom') $('customName').focus();
    if (which === 'plugin') $('customPluginPath').focus();
  }

  function formError(id, text) { $(id).textContent = text || ''; $(id).hidden = !text; }

  $('customForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    formError('customFormError', '');
    try {
      const item = await invoke('custom_create', {
        kind: $('customKind').value, name: $('customName').value, description: $('customDesc').value, body: $('customBody').value,
      });
      addLocalLog('AI', `saved the ${KIND_LABEL[item.kind].toLowerCase()} ${item.name}`, 'ok');
      showStatus(item.kind === 'prompt' ? `Saved. Type /${slug(item.name)} in the chat to run it.` : `Saved ${item.name} and turned it on.`);
      for (const id of ['customName', 'customDesc', 'customBody']) $(id).value = '';
      showForm(null);
      await load();
      // Now that the list has it: a look from before would switch it off again.
      if (item.kind !== 'prompt') toggle(item.id, true);
    } catch (err) { formError('customFormError', errText(err)); }
  });

  $('customPluginForm').addEventListener('submit', async (e) => {
    e.preventDefault();
    formError('customPluginError', '');
    const folder = $('customPluginPath').value.trim();
    if (!folder) { formError('customPluginError', "Enter the plugin folder's full path."); $('customPluginPath').focus(); return; }
    try {
      const res = await invoke('custom_add_plugin', { folder });
      addLocalLog('AI', `added the ${res.name} plugin (${res.files} files)`, 'ok');
      showStatus(`Added ${res.name}: ${res.files} skills, prompts and rules. Turn them on under Plugins.`);
      $('customPluginPath').value = '';
      showForm(null);
      cs.kind = 'plugin';
      await load();
    } catch (err) { formError('customPluginError', errText(err)); }
  });

  $('customKind').addEventListener('change', () => {
    $('customDesc').placeholder = $('customKind').value === 'prompt' ? 'Summarize the open board for a design review' : 'Review a KiCad board for clearance and stack-up problems';
  });

  /*── "/" suggestions in the message box ──*/
  const suggest = el('ul', { id: 'slashList', class: 'slash-list', role: 'listbox', 'aria-label': 'Prompts', hidden: true });
  $('aiForm').prepend(suggest);
  let pick = 0;
  function prompts() {
    const v = $('aiInput').value;
    const m = v.match(/^\/([\w.-]*)$/);
    if (!m) return [];
    return cs.items.filter((i) => runs(i) && slug(i.name).startsWith(slug(m[1]) || '')).slice(0, 8);
  }
  function renderSuggest() {
    const list = prompts();
    suggest.hidden = !list.length;
    pick = Math.min(pick, Math.max(list.length - 1, 0));
    suggest.replaceChildren(...list.map((i, n) => el('li', {
      role: 'option', 'aria-selected': String(n === pick), class: 'slash-item',
      onmousedown: (e) => { e.preventDefault(); choose(i); },
    }, el('span', { class: 'slash' }, `/${slug(i.name)}`), el('span', { class: 'custom-desc' }, i.description || i.source))));
  }
  function choose(i) {
    $('aiInput').value = `/${slug(i.name)} `;
    suggest.hidden = true;
    autosizeInput();
    renderSendButton();
    $('aiInput').focus();
  }
  $('aiInput').addEventListener('input', () => {
    if ($('aiInput').value.startsWith('/') && !cs.loaded && !looking) load().then(() => { if (document.activeElement === $('aiInput')) renderSuggest(); });
    renderSuggest();
  });
  $('aiInput').addEventListener('keydown', (e) => {
    if (suggest.hidden) return;
    const list = prompts();
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      pick = (pick + (e.key === 'ArrowDown' ? 1 : list.length - 1)) % list.length;
      renderSuggest();
    } else if ((e.key === 'Tab' || e.key === 'Enter') && list[pick]) {
      e.preventDefault();
      e.stopImmediatePropagation();
      choose(list[pick]);
    } else if (e.key === 'Escape') {
      suggest.hidden = true;
    }
  }, true);
  $('aiInput').addEventListener('blur', () => { suggest.hidden = true; });

  /*── Wiring ──*/
  $('aiCustomize').addEventListener('click', () => setOpen($('customize').hidden));
  $('customDone').addEventListener('click', () => setOpen(false));
  $('customRefresh').addEventListener('click', () => load(true));
  $('customSearch').addEventListener('input', (e) => { cs.query = e.target.value; render(); });
  $('customNew').addEventListener('click', () => showForm($('customForm').hidden ? 'custom' : null));
  $('customPluginOpen').addEventListener('click', () => showForm($('customPluginForm').hidden ? 'plugin' : null));
  $('customCancel').addEventListener('click', () => showForm(null));
  $('customPluginCancel').addEventListener('click', () => showForm(null));
  for (const b of $('customKinds').querySelectorAll('[role=radio]')) {
    b.addEventListener('click', () => { cs.kind = b.dataset.kind; render(); });
  }
  $('customize').addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.stopPropagation(); setOpen(false); } });
  document.addEventListener('studio:folder', () => { cs.loaded = false; if (!$('customize').hidden || cs.on.size) load(); });

  window.studio.customContext = customContext;
  window.studio.expandPrompt = expandPrompt;
  // Scan once in the background shortly after start: reading other apps'
  // folders through WSL takes a few seconds, so the sheet opens ready.
  if (!prefs.loadLate) setTimeout(ready, 1500);
  render();
})();
