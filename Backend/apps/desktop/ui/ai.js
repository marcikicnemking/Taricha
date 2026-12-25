// Taricha: the AI assistant: sessions, answers as they come in, and the model picker.
// Uses data.js and state.js. sessions.js saves the sessions.

/*──────────────────────────────────────────────
  AI chat
──────────────────────────────────────────────*/
function contextTools() {
  return connectedTools().filter((t) => state.chips[t.id] && isUp(t));
}

function systemPrompt(tools, acts = false) {
  const lines = [
    'You are the assistant inside Taricha, a local desktop studio for engineering and creative work.',
    state.discipline === NO_FIELD
      ? 'No discipline is chosen. Ask which field applies when units or rules matter.'
      : `Active discipline: ${disciplineName(state.discipline)}. Apply that discipline's usual rules and units.`,
  ];
  const pack = window.studio.packNote?.();
  if (pack) lines.push(pack);
  if (tools.length) {
    lines.push('Connected tools the user shared: ' + tools.map((t) => `${t.name} (${toolLink(t.id)}, ${t.display_mode} mode)`).join('; ') + '.');
  } else {
    lines.push('No tool context was shared.');
  }
  lines.push('Give the answer first, in a few sentences; add details only when asked. Write formulas as plain text, not LaTeX.');
  if (!acts) lines.push('You can\'t change anything here. When the user wants that, say that Make changes, below the message box, lets you.');
  return lines.join('\n');
}

/*── Sessions ───────────────────────────────────
  Each chat is its own session with its own messages, draft, attachments and
  running answer, so several can work at once. sessions.js draws the tabs and
  the list, and keeps sessions in files through the core. */
function makeSession(info = {}) {
  return {
    id: info.id || Date.now().toString(36) + '-' + Math.random().toString(36).slice(2, 10),
    title: info.title || 'New session',
    updated: info.updated || 0,
    loaded: !info.id,        // a saved session's messages are read when it is first shown
    messages: [],            // { role: user | assistant | error, content, ... } (see renderSaved)
    box: el('div', { class: 'session-log' }),
    attachments: [],
    draft: '',
    scroll: Infinity,
    current: null,           // the answer being written
    unread: false,           // finished while another session was in front
  };
}
let active = makeSession();
const sessions = new Map([[active.id, active]]);   // every session, open or not, by id
els.aiMessages.append(active.box);

function toBottom(s) {
  if (s === active) els.aiMessages.scrollTop = els.aiMessages.scrollHeight;
  else s.scroll = Infinity;
}

function appendMessage(s, kind, text, source) {
  const node = el('div', { class: `msg ${kind}` }, text);
  if (source) node.append(el('div', { class: 'source' }, source));
  s.box.append(node);
  if (s === active) els.aiEmpty.hidden = true;
  return node;
}

/*── Answer formatting ──────────────────────────
  A small Markdown subset (headings, lists, code, tables, bold, italic,
  inline code), built as DOM nodes: model text never becomes HTML. */
function inlineMd(text) {
  const out = [];
  const re = /(`[^`\n]+`|\*\*[^*\n]+\*\*|__[^_\n]+__|\*[^*\s][^*\n]*\*|\[[^\]\n]+\]\([^)\s]+\))/g;
  let last = 0;
  for (const m of text.matchAll(re)) {
    if (m.index > last) out.push(text.slice(last, m.index));
    const t = m[0];
    if (t[0] === '`') out.push(el('code', {}, t.slice(1, -1)));
    else if (t.startsWith('**') || t.startsWith('__')) out.push(el('strong', {}, inlineMd(t.slice(2, -2))));
    else if (t[0] === '*') out.push(el('em', {}, inlineMd(t.slice(1, -1))));
    else {
      // Links show their text only; the app opens nothing from model output.
      const [, label, url] = t.match(/^\[([^\]]+)\]\(([^)]+)\)$/);
      out.push(el('span', { class: 'md-link', title: url }, label));
    }
    last = m.index + t.length;
  }
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function renderMarkdown(text) {
  const frag = document.createDocumentFragment();
  const lines = text.replace(/\r/g, '').split('\n');
  let para = [];
  let list = null;
  const flushPara = () => {
    if (para.length) frag.append(el('p', {}, inlineMd(para.join('\n'))));
    para = [];
  };
  const flushList = () => { if (list) frag.append(list); list = null; };
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i];
    const act = line.match(/^\s*(`{3,})\s*act[ :]/);
    if (act) {   // what the AI wants to do is on a card
      while (++i < lines.length && !(/^\s*`{3,}\s*$/.test(lines[i]) && lines[i].trim().length >= act[1].length));
      continue;
    }
    const fence = line.match(/^\s*```\s*([\w+-]*)/);
    if (fence) {
      flushPara(); flushList();
      const code = [];
      while (++i < lines.length && !/^\s*```/.test(lines[i])) code.push(lines[i]);
      frag.append(el('pre', { 'data-lang': fence[1] || null }, el('code', {}, code.join('\n'))));
      continue;
    }
    if (/^\s*\|.*\|\s*$/.test(line)) {
      flushPara(); flushList();
      const rows = [];
      for (; i < lines.length && /^\s*\|.*\|\s*$/.test(lines[i]); i++) rows.push(lines[i]);
      i--;
      const cells = (r) => r.trim().slice(1, -1).split('|').map((c) => c.trim());
      const body = rows.filter((r) => !/^\s*\|[\s:|-]+\|\s*$/.test(r)).map(cells);
      const [head, ...rest] = body;
      frag.append(el('div', { class: 'md-table' }, el('table', {},
        head ? el('thead', {}, el('tr', {}, head.map((c) => el('th', {}, inlineMd(c))))) : null,
        el('tbody', {}, rest.map((r) => el('tr', {}, r.map((c) => el('td', {}, inlineMd(c)))))))));
      continue;
    }
    const heading = line.match(/^\s*#{1,6}\s+(.*)$/);
    if (heading) { flushPara(); flushList(); frag.append(el('h4', {}, inlineMd(heading[1]))); continue; }
    const bullet = line.match(/^\s*[-*+]\s+(.*)$/);
    const numbered = line.match(/^\s*(\d+)[.)]\s+(.*)$/);
    if (bullet || numbered) {
      flushPara();
      const tag = bullet ? 'ul' : 'ol';
      if (!list || list.tagName.toLowerCase() !== tag) {
        flushList();
        list = el(tag, numbered && numbered[1] !== '1' ? { start: numbered[1] } : {});
      }
      list.append(el('li', {}, inlineMd(bullet ? bullet[1] : numbered[2])));
      continue;
    }
    const quote = line.match(/^\s*>\s?(.*)$/);
    if (quote) { flushPara(); flushList(); frag.append(el('blockquote', {}, inlineMd(quote[1]))); continue; }
    if (!line.trim()) { flushPara(); flushList(); continue; }
    if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) { flushPara(); flushList(); frag.append(el('hr')); continue; }
    if (list && /^\s{2,}\S/.test(line)) { list.lastChild.append(' ', ...inlineMd(line.trim())); continue; }
    flushList();
    para.push(line);
  }
  flushPara(); flushList();
  return frag;
}

// How much of an answer is final: up to the last blank line outside a code
// block. What follows can't change how that part looks.
function settledLength(text) {
  let settled = 0, code = false;
  for (let at = 0, end; (end = text.indexOf('\n', at)) >= 0; at = end + 1) {
    const line = text.slice(at, end);
    if (/^\s*```/.test(line)) code = !code;
    else if (!code && !line.trim()) settled = end + 1;
  }
  return settled;
}

/*── Attachments ────────────────────────────────*/
const MAX_FILE_BYTES = 20 * 1024 * 1024;
const MAX_TEXT_CHARS = 120000;
const IMAGE_TYPES = ['image/png', 'image/jpeg', 'image/webp', 'image/gif'];
// The composer always shows the session in front.
Object.defineProperties(state, {
  attachments: { get: () => active.attachments, set: (v) => { active.attachments = v; } },
  aiStreaming: { get: () => Boolean(active.current) },
});

function fileKind(file) {
  if (IMAGE_TYPES.includes(file.type)) return 'image';
  if (file.type === 'application/pdf' || /\.pdf$/i.test(file.name)) return 'pdf';
  if (file.type.startsWith('text/') || /\.(txt|md|csv|json|xml|svg|toml|ya?ml|ini|log|py|rs|ts|js|html|css|c|cpp|h|java|cs|dxf|ifc|step|stp|gcode|kicad_pcb)$/i.test(file.name)) return 'text';
  return null;
}

function bytesToBase64(buf) {
  const bytes = new Uint8Array(buf);
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}

function readAs(file, how) {
  return new Promise((resolve, reject) => {
    const r = new FileReader();
    r.onload = () => resolve(r.result);
    r.onerror = () => reject(r.error);
    r[how](file);
  });
}

const sizeLabel = (n) => n < 1024 * 1024 ? `${Math.max(1, Math.round(n / 1024))} KB` : `${(n / 1024 / 1024).toFixed(1)} MB`;

async function addFiles(files) {
  const s = active;   // reading takes a moment; the user may switch sessions
  for (const file of files) {
    const kind = fileKind(file);
    if (!kind) { showStatus(`${file.name} can't be attached. Attach PDFs, images or text files.`, true); continue; }
    if (file.size > MAX_FILE_BYTES) { showStatus(`${file.name} is larger than 20 MB.`, true); continue; }
    const item = { id: Math.random().toString(36).slice(2), name: file.name, kind, size: file.size, ready: false, error: '' };
    s.attachments.push(item);
    renderAttachments();
    try {
      if (kind === 'image') {
        item.dataUrl = await readAs(file, 'readAsDataURL');
      } else if (kind === 'pdf') {
        item.text = await invoke('read_pdf_text', { data_base64: bytesToBase64(await readAs(file, 'readAsArrayBuffer')) });
      } else {
        item.text = await readAs(file, 'readAsText');
      }
      if (item.text && item.text.length > MAX_TEXT_CHARS) item.text = item.text.slice(0, MAX_TEXT_CHARS) + '\n[… cut: the file is longer]';
      item.ready = true;
    } catch (e) {
      item.error = errText(e);
      showStatus(`${file.name}: ${item.error}`, true);
    }
    renderAttachments();
  }
}

function removeAttachment(id) {
  state.attachments = state.attachments.filter((a) => a.id !== id);
  renderAttachments();
  els.aiInput.focus();
}

function renderAttachments() {
  const list = state.attachments;
  els.aiAttachments.hidden = !list.length;
  els.aiAttachments.replaceChildren(...list.map((a) => el('li', { class: `attachment${a.error ? ' is-error' : ''}`, title: a.error || a.name },
    a.kind === 'image' && a.dataUrl
      ? el('img', { src: a.dataUrl, alt: '' })
      : el('span', { class: 'attachment-kind' }, a.kind === 'pdf' ? 'PDF' : a.kind === 'image' ? 'IMG' : 'TXT'),
    el('span', { class: 'attachment-name' }, a.name),
    el('span', { class: 'attachment-meta' }, a.error ? 'failed' : a.ready ? sizeLabel(a.size) : 'reading…'),
    el('button', { type: 'button', class: 'attachment-remove', 'aria-label': `Remove ${a.name}`, onclick: () => removeAttachment(a.id) }, '×'))));
  renderSendButton();
}

/*── Composer ───────────────────────────────────*/
function renderSendButton() {
  const streaming = state.aiStreaming;
  const busy = (state.attachments || []).some((a) => !a.ready && !a.error);
  const hasInput = els.aiInput.value.trim() || (state.attachments || []).some((a) => a.ready);
  els.aiSend.classList.toggle('is-stop', streaming);
  els.aiSend.setAttribute('aria-label', streaming ? 'Stop the answer' : 'Send message');
  els.aiSend.title = streaming ? 'Stop' : busy ? 'Reading the attached files…' : 'Send (Enter)';
  els.aiSend.disabled = !streaming && (busy || !hasInput);
}

function autosizeInput() {
  els.aiInput.style.height = 'auto';
  els.aiInput.style.height = Math.min(els.aiInput.scrollHeight, 200) + 'px';
}

function initComposer() {
  els.aiAttach.addEventListener('click', () => els.aiFile.click());
  els.aiThink.addEventListener('click', () => { savePrefs({ think: !prefs.think }); renderProvider(); checkSpeed(); });
  els.aiInput.addEventListener('focus', () => {
    // Loaded again while the user types, so the answer doesn't wait for it.
    if (S_acts() || !state.settingsSaved || !providerInfo(prefs.provider).local || Date.now() - lastAsked < 240000) return;
    lastAsked = Date.now();
    invoke('warm_model').catch(() => {});
  });
  els.aiFile.addEventListener('change', () => { addFiles([...els.aiFile.files]); els.aiFile.value = ''; });
  els.aiInput.addEventListener('input', () => { autosizeInput(); renderSendButton(); });
  els.aiInput.addEventListener('keydown', (e) => {
    // Enter sends, Shift+Enter starts a new line.
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      if (!state.aiStreaming && !els.aiSend.disabled) els.aiForm.requestSubmit();
    }
  });
  els.aiInput.addEventListener('paste', (e) => {
    const files = [...(e.clipboardData ? e.clipboardData.files : [])];
    if (files.length) { e.preventDefault(); addFiles(files); }
  });
  els.aiForm.addEventListener('dragover', (e) => { e.preventDefault(); els.aiForm.classList.add('is-drop'); });
  els.aiForm.addEventListener('dragleave', () => els.aiForm.classList.remove('is-drop'));
  els.aiForm.addEventListener('drop', (e) => {
    e.preventDefault();
    els.aiForm.classList.remove('is-drop');
    addFiles([...e.dataTransfer.files]);
  });
  renderSendButton();
}

/*── Sending ────────────────────────────────────*/
// Text and PDF content goes into the message text (every server reads that);
// images go as image parts, which only vision models accept.
function buildUserContent(text, files) {
  let body = text;
  for (const f of files.filter((a) => a.kind !== 'image')) {
    body += `\n\nAttached file "${f.name}":\n\`\`\`\n${f.text}\n\`\`\``;
  }
  const images = files.filter((a) => a.kind === 'image');
  if (!images.length) return body;
  return [{ type: 'text', text: body || 'Look at the attached image.' }, ...images.map((a) => ({ type: 'image_url', image_url: { url: a.dataUrl } }))];
}

function userBubble(s, text, files) {
  const node = appendMessage(s, 'user', text);
  if (files.length) {
    node.append(el('div', { class: 'msg-files' }, files.map((f) => f.kind === 'image' && f.dataUrl
      ? el('img', { src: f.dataUrl, alt: f.name, title: f.name })
      : el('span', { class: 'msg-file' }, f.name))));
  }
}

// What goes to the model: the last messages, without the UI's own notes.
// An answer that did something has its turns: what it wrote and what came of it.
function forModel(s) {
  const all = s.messages.filter((m) => m.role !== 'error' && (m.content.length || m.turns)).slice(-20)
    .flatMap((m) => m.turns || [{ role: m.role, content: m.content }]);
  if (!S_acts() || !providerInfo(prefs.provider).local) return all;
  // A model on this computer reads slowly and remembers the start, so that
  // stays the same for a while and then a good piece goes at once.
  const size = (list) => list.reduce((n, m) => n + m.content.length, 0);
  s.from ||= 0;
  let from = Math.min(s.from, all.length - 1);
  if (size(all.slice(from)) > 7000) while (from < all.length - 1 && (size(all.slice(from)) > 3000 || all[from].role !== 'user')) from += 1;
  if (from !== s.from) { s.from = from; s.now = ''; }
  return all.slice(from);
}
const S_acts = () => Boolean(window.studio.agent?.on());

function titleFrom(text, files) {
  const line = (text || (files[0] ? files[0].name : '')).replace(/\s+/g, ' ').trim();
  return line.length > 48 ? line.slice(0, 47).trimEnd() + '…' : line || 'New session';
}

async function sendAIMessage() {
  const s = active;
  const typed = els.aiInput.value.trim();
  const files = s.attachments.filter((a) => a.ready);
  if ((!typed && !files.length) || s.current || !s.loaded) return;
  if (s.attachments.some((a) => !a.ready && !a.error)) return;
  const agent = window.studio.agent, acts = S_acts();
  const about = agent && !files.length ? await agent.about(typed) : null;
  const simple = acts && !about && !files.length ? await agent.easy(typed) : null;
  if (s.current || els.aiInput.value.trim() !== typed) return;   // sent twice, or typed on
  if (!simple && !about && !state.settingsSaved) {
    els.providerCard.open = true;
    (state.source === 'local' ? els.scanModels : els.aiModel).focus();
    showStatus('Choose a model first: find a local one or paste an API key.', true);
    return;
  }

  if (!s.messages.length) s.title = titleFrom(typed, files);
  userBubble(s, typed, files);   // the chat shows what was typed; the model gets the prompt's text
  els.aiInput.value = '';
  autosizeInput();
  s.attachments = [];
  renderAttachments();
  const tools = contextTools();
  const pack = packLabel(state.discipline);
  const cur = startTurn(s);
  renderProvider();
  renderSessions();

  try {
    // Kept before anything is waited for: Stop adds the answer right away.
    const asked = { role: 'user', content: buildUserContent(typed, files), shown: typed, files: files.map(({ name, kind }) => ({ name, kind })) };
    s.messages.push(asked);
    if (about) { agent.aboutTurn(cur, about); return; }
    if (simple) { saveSession(s); await agent.easyTurn(cur, simple); return; }
    // Customizations (custom.js): "/name" runs a saved prompt; skills and rules
    // that are on go into the system message.
    const S = window.studio;
    const ran = S.expandPrompt && typed.startsWith('/') ? await S.expandPrompt(typed) : null;
    const custom = S.customContext ? await S.customContext() : { system: '', names: [], partial: [] };
    if (ran) asked.content = buildUserContent(ran.text, files);
    if (acts) {
      forModel(s);   // cuts what is too long first
      cur.start = await agent.start(s, custom.system);
      // What is open now goes with the message, so the instructions before it stay the same.
      const now = await agent.now(typed);
      // Told again only when something changed: a local model reads slowly.
      const before = `${s.note ? `[Before this: ${s.note}]\n` : ''}${now.text === (s.now || s.warm.now) ? '' : now.text}`;
      s.now = now.text;
      cur.read = now.read.join(', ') || files.map((f) => f.name).join(', ');
      s.note = '';
      if (typeof asked.content === 'string') asked.content = before + asked.content; else asked.content[0].text = before + asked.content[0].text;
      cur.question = agent.asks(typed);
    }
    saveSession(s);
    if (s.current !== cur) return;   // stopped meanwhile

    const chipNote = tools.length ? `${tools.length} chip${tools.length > 1 ? 's' : ''}` : 'no chips';
    addLocalLog('AI', `context sent: ${chipNote}, rules: ${pack}${files.length ? `, ${files.length} file(s)` : ''}`, 'ok');
    for (const f of files) {
      addStep(cur, f.kind === 'image' ? `Attached the image ${f.name}` : `Read ${f.name}`,
        f.kind === 'image' ? sizeLabel(f.size) : `${f.text.length.toLocaleString()} characters`, 'done');
    }
    if (ran) addStep(cur, `Ran the prompt /${ran.name}`, '', 'done');
    if (custom.names.length) {
      addStep(cur, 'Used customizations', custom.names.join(', ') + (custom.partial.length ? `; only described: ${custom.partial.join(', ')}` : ''), 'done');
    }
    addStep(cur, 'Shared context', tools.length ? `${tools.map((t) => t.name).join(', ')}; ${pack}` : `${pack}, no tool chips`, 'done');
    cur.waitStep = addStep(cur, `Asked ${prefs.model}`, providerInfo(prefs.provider).local ? (prefs.serverName || 'local server') : providerInfo(prefs.provider).label, 'active');

    lastAsked = Date.now();
    if (!acts) cur.start = [{ role: 'system', content: systemPrompt(tools) + custom.system }];
    cur.start.push(...forModel(s));
    if (s.current !== cur) return;
    await ask(cur);
  } catch (e) {
    finishStream(cur, errText(e));
  }
}

const ask = (cur) => invoke('chat_stream', {
  turn: cur.turn,
  req: {
    messages: [...cur.start, ...cur.turns],
    temperature: S_acts() ? 0.2 : 0.4,
    max_tokens: 4096,
    // On a laptop the thinking alone takes minutes, so a local model does it
    // only when asked. What an online model thinks shows as before.
    think: !!prefs.think,
  },
});

/*── One assistant turn: a collapsed "work" block, then the answer ──*/
function workBlock(label, className) {
  const text = el('span', { class: 'work-label' }, label);
  const steps = el('ol', { class: 'work-steps' });
  const node = el('details', { class: `work ${className}` },
    el('summary', {}, el('span', { class: 'work-dot', 'aria-hidden': 'true' }), text, svgIcon('M6 9l6 6 6-6', 'work-chevron')),
    steps);
  return { node, text, steps };
}

function startTurn(s) {
  const work = workBlock('Working…', 'is-active');
  const cur = {
    session: s, turn: Math.random().toString(36).slice(2), text: '', reasoning: '', thinking: false, started: Date.now(),
    work: work.node, summaryText: work.text, steps: work.steps, stepLog: [], answer: el('div', { class: 'answer' }),
    turns: [], from: 0, did: [], wrong: 0, waiting: new Map(), cards: el('div', { class: 'act-cards' }),   // see agent.js
    settled: 0, tail: [],    // how much of the text is drawn for good, and the nodes of the rest
  };
  s.current = cur;
  s.box.append(el('div', { class: 'msg ai' }, cur.work, cur.answer, cur.cards));
  toBottom(s);
  cur.timer = setInterval(() => renderStreamStatus(cur), 1000);
  renderStreamStatus(cur);
  return cur;
}

function stepNode({ label, detail, status }) {
  return el('li', { class: `work-step is-${status}` },
    el('span', { class: 'step-mark', 'aria-hidden': 'true' }),
    el('span', { class: 'step-label' }, label),
    detail ? el('span', { class: 'step-detail' }, detail) : null);
}

function addStep(cur, label, detail, status) {
  const step = { data: { label, detail, status } };
  step.node = stepNode(step.data);
  cur.stepLog.push(step);
  cur.steps.append(step.node);
  return step;
}

function setStep(step, status) {
  if (!step) return;
  step.data.status = status;
  step.node.className = `work-step is-${status}`;
}

const elapsed = (cur) => Math.max(1, Math.round((Date.now() - cur.started) / 1000));

// The block's one-line summary, updated every second while the model works.
function renderStreamStatus(cur) {
  if (cur.session.current !== cur) return;
  const phase = cur.waiting.size ? 'Waiting for your answer' : cur.asking ? 'Doing it' : cur.text.length > cur.from ? 'Writing the answer' : cur.thinking ? 'Thinking' : 'Waiting for the model';
  cur.summaryText.textContent = `${phase}… ${elapsed(cur)}s`;
  if (cur.phase !== phase) {
    cur.phase = phase;
    if (cur.session === active) els.aiStreamStatus.textContent = phase;
  }
}

async function stopStream(s = active) {
  const cur = s.current;
  if (!cur) return;
  finishStream(cur, null, { stopped: true });
  try { await invoke('chat_cancel', { turn: cur.turn }); } catch { /* the reply ends either way */ }
}

function closeTurn(cur, outcome) {
  for (const step of cur.stepLog) if (step.data.status === 'active') setStep(step, outcome === 'error' ? 'failed' : 'done');
  const secs = elapsed(cur);
  cur.label = outcome === 'stopped' ? `Stopped after ${secs}s`
    : outcome === 'error' ? `Failed after ${secs}s`
    : cur.reasoning ? `Thought and answered in ${secs}s` : `Answered in ${secs}s, ${cur.stepLog.length} steps`;
  cur.summaryText.textContent = cur.label;
  cur.work.classList.remove('is-active');
  cur.work.classList.add(`is-${outcome}`);
  if (cur.thinkStep) cur.thinkStep.data.reasoning = cur.reasoning;
  cur.session.messages.push({
    role: 'assistant', content: cur.text,
    ...(cur.turns.length && (cur.did.length || cur.turns.length > 1) ? { turns: cur.turns, did: cur.did } : {}),
    work: { label: cur.label, outcome, steps: cur.stepLog.map((x) => x.data) },
  });
}

function showError(s, content, source) {
  appendMessage(s, 'error', content, source);
  toBottom(s);
  s.messages.push({ role: 'error', content, source });
}

function finishStream(cur, error, { stopped = false } = {}) {
  const s = cur.session;
  if (s.current !== cur) return;
  clearInterval(cur.timer);
  window.studio.agent?.end(cur);
  flushAnswer(cur);
  if (stopped) {
    addStep(cur, 'Stopped', cur.text ? 'The answer is incomplete.' : '', 'stopped');
    closeTurn(cur, 'stopped');
    addLocalLog('AI', 'chat', 'stopped');
  } else if (error) {
    addStep(cur, "The model didn't answer", error, 'failed');
    closeTurn(cur, 'error');
    showError(s, `The model didn't answer: ${error}`, providerInfo(prefs.provider).local
      ? 'Check that the model server is still running, then try again.'
      : 'Check the API key and model in AI settings.');
    addLocalLog('AI', 'chat', `error: ${error}`);
  } else {
    if (cur.text) addStep(cur, 'Done', '', 'done');
    closeTurn(cur, 'done');
    if (!cur.text && !cur.did.length) {
      showError(s, 'The model finished without an answer.', cur.thinking
        ? 'It used the whole reply on thinking. Click the button above to read it, then ask again.'
        : 'Try asking again.');
    }
  }
  const result = stopped ? 'Stopped' : error ? 'The model did not answer' : 'Answer finished';
  els.aiStreamStatus.textContent = s === active ? result : `${s.title}: ${result}`;
  s.current = null;
  s.unread = s !== active;
  saveSession(s);
  renderSessions();
  renderProvider();
}

// Draw the new part of the answer, at most once per frame.
function flushAnswer(cur) {
  cancelAnimationFrame(cur.frame);
  cur.frame = 0;
  const m = els.aiMessages;
  const follow = cur.session === active && m.scrollHeight - m.scrollTop - m.clientHeight < 60;
  const rest = cur.text.slice(cur.settled);
  const more = settledLength(rest);
  for (const node of cur.tail) node.remove();
  if (more) cur.answer.append(renderMarkdown(rest.slice(0, more)));
  const tail = renderMarkdown(rest.slice(more));
  cur.tail = [...tail.childNodes];
  cur.answer.append(tail);
  cur.settled += more;
  const thought = cur.thoughtText;
  if (thought && thought.length < cur.reasoning.length) {
    thought.appendData(cur.reasoning.slice(thought.length));
    thought.parentNode.scrollTop = thought.parentNode.scrollHeight;
  }
  if (follow) m.scrollTop = m.scrollHeight;
}
function scheduleFlush(cur) {
  if (!cur.frame) cur.frame = requestAnimationFrame(() => flushAnswer(cur));
}

/*── A saved session's messages ──*/
function renderSaved(s) {
  s.box.replaceChildren();
  for (const m of s.messages) {
    if (m.role === 'error') appendMessage(s, 'error', m.content, m.source);
    else if (m.role === 'user') {
      const parts = Array.isArray(m.content) ? m.content : [];
      const urls = parts.filter((p) => p.type === 'image_url').map((p) => p.image_url.url);
      userBubble(s, m.shown || '', (m.files || []).map((f) => f.kind === 'image' ? { ...f, dataUrl: urls.shift() } : f));
    } else {
      const work = workBlock(m.work.label, `is-${m.work.outcome}`);
      const thought = m.work.steps.find((x) => x.reasoning);
      if (thought) work.steps.before(el('div', { class: 'reasoning' }, thought.reasoning));
      work.steps.append(...m.work.steps.map(stepNode));
      s.box.append(el('div', { class: 'msg ai' }, work.node, el('div', { class: 'answer' }, renderMarkdown(m.content)), (m.did || []).map((d) => window.studio.agent.shown(d))));
    }
  }
}

/*── Pieces of answers, each for the turn that asked ──*/
const turnOf = (event) => {
  const id = event && event.payload && event.payload.turn;
  for (const s of sessions.values()) if (s.current && s.current.turn === id) return s.current;
  return null;
};
const messageOf = (event) => String(event.payload.message || '');

tauriEvent('stream-chunk', (event) => {
  const cur = turnOf(event);
  if (!cur || !messageOf(event)) return;
  if (cur.text.length === cur.from) {
    for (const x of cur.stepLog) if (x.data.status === 'active') setStep(x, 'done');
    setStep(cur.waitStep, 'done');
    setStep(cur.thinkStep, 'done');
    addStep(cur, 'Writing the answer', '', 'active');
  }
  cur.text += messageOf(event);
  renderStreamStatus(cur);
  scheduleFlush(cur);
});
tauriEvent('stream-thinking', (event) => {
  const cur = turnOf(event);
  if (!cur) return;
  if (!cur.thinking) {
    cur.thinking = true;
    setStep(cur.waitStep, 'done');
    cur.thoughtText = new Text();
    cur.thinkStep = addStep(cur, 'Thinking', '', 'active');
    cur.steps.before(el('div', { class: 'reasoning' }, cur.thoughtText));
    renderStreamStatus(cur);
  }
  cur.reasoning += messageOf(event);
  scheduleFlush(cur);
});
tauriEvent('stream-error', (event) => {
  const cur = turnOf(event);
  if (cur) finishStream(cur, messageOf(event) || 'unknown error');
});
tauriEvent('stream-done', (event) => {
  const cur = turnOf(event);
  if (!cur) return;
  if (!window.studio.agent) { finishStream(cur, null); return; }
  window.studio.agent.after(cur).then((goesOn) => { if (!goesOn) finishStream(cur, null); }, (e) => finishStream(cur, errText(e)));
});

els.aiForm.addEventListener('submit', (e) => {
  e.preventDefault();
  if (state.aiStreaming) stopStream(); else sendAIMessage();
});
initComposer();

/*──────────────────────────────────────────────
  AI settings
──────────────────────────────────────────────*/
function renderSource() {
  for (const b of els.aiSource.querySelectorAll('button')) {
    const on = b.dataset.source === state.source;
    b.setAttribute('aria-checked', String(on));
    b.tabIndex = on ? 0 : -1;
  }
  els.localPane.hidden = state.source !== 'local';
  els.onlinePane.hidden = state.source !== 'online';
}

function setSource(source) {
  state.source = source;
  savePrefs({ source });
  renderSource();
  if (source === 'local' && !state.scan && !state.scanningModels) scanLocalModels();
  if (source === 'online') { syncOnlineForm(); els.aiApiKey.focus(); }
}

/* Local models ─────────────────────────────── */
// Installed models that aren't served right now: shown with how to start them.
function installedGroup(item) {
  const shown = item.models.slice(0, 6);
  const more = item.models.length - shown.length;
  return el('details', { class: 'installed' },
    el('summary', {}, el('span', {}, item.app), el('span', { class: 'model-server' }, `${item.models.length} not running`)),
    el('p', { class: 'hint' }, item.hint),
    el('ul', { class: 'installed-models' }, shown.map((m) => el('li', { title: m }, m))),
    more > 0 ? el('p', { class: 'hint' }, `and ${more} more in ${item.path}`) : el('p', { class: 'hint path', title: item.path }, item.path));
}

function renderLocalList() {
  const scan = state.scan;
  els.scanModels.disabled = state.scanningModels;
  els.scanModels.textContent = state.scanningModels ? 'Looking…' : scan ? 'Scan again' : 'Find local models';
  if (state.scanningModels) { els.scanStatus.textContent = 'Checking running programs and model folders'; return; }
  if (!scan) { els.scanStatus.textContent = ''; els.localList.replaceChildren(); return; }

  const models = scan.servers.flatMap((srv) => srv.models.map((m) => ({ srv, m })));
  const installed = scan.installed || [];
  const usingLocal = state.settingsSaved && providerInfo(prefs.provider).local;
  els.scanStatus.textContent = models.length ? `${models.length} ready to use` : '';

  const nodes = models.map(({ srv, m }, i) => {
    const on = usingLocal && prefs.model === m && prefs.baseUrl === srv.base_url;
    return el('button', {
      type: 'button', class: 'model-option', role: 'radio', 'aria-checked': String(on),
      tabindex: on || (!usingLocal && i === 0) ? '0' : '-1',
      title: srv.base_url,
      onclick: () => useLocalModel(srv, m),
    }, el('span', { class: 'model-name' }, m), el('span', { class: 'model-server' }, srv.name));
  });

  if (!models.length) {
    const empty = scan.servers.filter((x) => !x.models.length).map((x) => x.name);
    nodes.push(el('p', { class: 'hint' }, empty.length
      ? `${empty.join(', ')} is running but has no models yet. Download one (for example: ollama pull qwen3), then scan again.`
      : installed.length
        ? 'No model server is running. The models below are installed: start their app, then scan again.'
        : 'No model server is running and no models were found on this computer. Install Ollama or LM Studio, download a model, then scan again.'));
    if (scan.wsl_nat) {
      nodes.push(el('p', { class: 'hint' }, 'Taricha runs inside WSL. A model server on Windows that only listens on 127.0.0.1 can\'t be reached: turn on mirrored networking (networkingMode=mirrored in .wslconfig) or start it on 0.0.0.0.'));
    }
  }
  if (installed.length) {
    nodes.push(el('p', { class: 'list-label' }, 'Installed, not running'), ...installed.map(installedGroup));
  }
  els.localList.replaceChildren(...nodes);
}

async function scanLocalModels() {
  state.scanningModels = true;
  renderLocalList();
  try {
    state.scan = await invoke('scan_local_models');
    addLocalLog('AI', `scan: ${state.scan.servers.map((x) => `${x.name} (${x.models.length})`).join(', ') || 'no servers'}; installed: ${(state.scan.installed || []).map((x) => x.app).join(', ') || 'none'}`, 'ok');
  } catch (e) {
    state.scan = { servers: [], installed: [], wsl_nat: false };
    reportError('Find local models', e);
  }
  state.scanningModels = false;
  renderLocalList();
}

let lastAsked = Date.now();   // the model was loaded or asked something

// Some models always think, which takes minutes on a laptop, also when Think
// first is off. Then the box offers one on this computer that answers at once.
async function checkSpeed() {
  const of = prefs.model;
  els.aiSlow.hidden = true;
  if (prefs.think || !state.settingsSaved || !providerInfo(prefs.provider).local) return;
  let other = null;
  try { other = await invoke('quicker_model'); } catch { return; }
  if (typeof other !== 'string' || prefs.model !== of || prefs.think) return;
  els.aiSlow.replaceChildren(
    el('span', {}, other ? `${of} always thinks before it answers, which can take minutes.` : `${of} always thinks before it answers, which can take minutes. For quick answers, add a model such as qwen3.5:4b.`),
    other ? el('button', { type: 'button', class: 'button', onclick: () => useLocalModel({ base_url: prefs.baseUrl, name: prefs.serverName || 'this computer' }, other) }, `Use ${other}`) : null);
  els.aiSlow.hidden = false;
}

// Picking a local model applies it at once: nothing to save, nothing to lose.
async function useLocalModel(srv, model) {
  try {
    await invoke('set_settings', { settings: { provider: 'local', model, base_url: srv.base_url, api_key: '' } });
    savePrefs({ provider: 'local', model, baseUrl: srv.base_url, serverName: srv.name, source: 'local' });
    state.settingsSaved = true;
    state.keyStore = 'none';
    els.providerCard.open = false;
    showStatus(`Using ${model} on ${srv.name}`);
    addLocalLog('AI', `model: ${model} on ${srv.name}`, 'ok');
    els.aiInput.focus();
  } catch (e) {
    reportError('Use local model', e);
  }
  renderProvider();
  renderLocalList();
  lastAsked = Date.now();
  checkSpeed();
}

/* Online models ────────────────────────────── */
function fillProviderSelect(selected) {
  els.aiProvider.replaceChildren(...Object.entries(PROVIDERS).filter(([, v]) => !v.local)
    .map(([id, v]) => el('option', { value: id, selected: id === selected }, v.label)));
}

async function refreshKeyState() {
  const provider = els.aiProvider.value;
  let store = 'none';
  try { store = await invoke('key_status', { provider }); } catch { /* treat as no key */ }
  els.forgetKey.hidden = store === 'none';
  if (!els.aiApiKey.value) {
    els.aiApiKey.placeholder = store === 'none' ? 'Paste your key' : 'A key is saved. Paste to replace it.';
    els.keyHint.textContent = store === 'session'
      ? 'Your system keychain isn\'t available, so the key is kept only until you close the app.'
      : 'The key goes to your system keychain, never to a file.';
  }
  return store;
}

function syncOnlineForm() {
  const p = providerInfo(prefs.provider).local ? 'openai' : (prefs.provider || 'openai');
  fillProviderSelect(p);
  els.aiBaseUrl.value = !providerInfo(prefs.provider).local && prefs.baseUrl ? prefs.baseUrl : providerInfo(p).base;
  if (!providerInfo(prefs.provider).local && prefs.model) els.aiModel.value = prefs.model;
  els.addressBox.open = p === 'custom';
  refreshKeyState();
}

let pickedByHand = Boolean(prefs.provider) && !providerInfo(prefs.provider).local;   // the user chose the provider in the list, now or before
function onProviderChange() {
  const p = providerInfo(els.aiProvider.value);
  els.aiBaseUrl.value = p.base;
  els.addressBox.open = els.aiProvider.value === 'custom';
  els.aiModel.value = '';
  els.aiModelList.replaceChildren();
  dropModelLoad();
  refreshKeyState();
}

let loadSeq = 0, keyTimer = 0;
// Forget a load that waits or runs: it was for another key or provider.
function dropModelLoad() {
  clearTimeout(keyTimer);
  loadSeq += 1;
  els.loadModels.disabled = false;
  els.loadModels.textContent = 'Load models';
  els.keyHint.textContent = '';
}
async function loadOnlineModels() {
  clearTimeout(keyTimer);
  const base = els.aiBaseUrl.value.trim();
  if (!base) { showStatus('Enter the server address first.', true); els.addressBox.open = true; els.aiBaseUrl.focus(); return; }
  const seq = ++loadSeq;
  els.loadModels.disabled = true;
  els.loadModels.textContent = 'Loading…';
  try {
    const models = await invoke('list_models', { provider: els.aiProvider.value, base_url: base, api_key: els.aiApiKey.value.trim() });
    if (seq !== loadSeq) return;
    els.aiModelList.replaceChildren(...models.map((m) => el('option', { value: m })));
    els.keyHint.textContent = models.length
      ? `${models.length} model${models.length > 1 ? 's' : ''} available: pick one in the Model box.`
      : 'The provider listed no models. Type the model name.';
    if (models.length && !models.includes(els.aiModel.value)) els.aiModel.value = '';
    els.aiModel.focus();
  } catch (e) {
    if (seq !== loadSeq) return;
    els.keyHint.textContent = `Couldn't load models: ${errText(e)}. You can still type the model name.`;
  } finally {
    if (seq === loadSeq) { els.loadModels.disabled = false; els.loadModels.textContent = 'Load models'; }
  }
}

els.aiApiKey.addEventListener('input', () => {
  clearTimeout(keyTimer);
  const key = els.aiApiKey.value.trim();
  // Many providers have keys that begin with sk-: that says OpenAI only while the user picked none.
  let guess = providerForKey(key);
  const sure = Boolean(guess) && (guess !== 'openai' || key.startsWith('sk-proj-'));
  if (!sure && pickedByHand) guess = null;
  if (guess && guess !== els.aiProvider.value) {
    els.aiProvider.value = guess;
    onProviderChange();
  }
  if (key.length <= 12) return;
  // By itself a key goes only to the provider it is surely from, at that provider's own address.
  if (sure && els.aiBaseUrl.value.trim() === PROVIDERS[guess].base) {
    els.keyHint.textContent = `Looks like a ${PROVIDERS[guess].label} key. Checking it…`;
    keyTimer = setTimeout(loadOnlineModels, 500);
  } else {
    els.keyHint.textContent = `Is this key for ${providerInfo(els.aiProvider.value).label}? If not, choose its provider below. Then click Load models: your key is sent only when you do.`;
  }
});
els.aiProvider.addEventListener('change', () => { pickedByHand = true; onProviderChange(); });
els.loadModels.addEventListener('click', loadOnlineModels);
els.scanModels.addEventListener('click', scanLocalModels);
els.aiSource.addEventListener('click', (e) => {
  const b = e.target.closest('button[data-source]');
  if (b) setSource(b.dataset.source);
});
els.aiSource.addEventListener('keydown', (e) => {
  if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown'].includes(e.key)) return;
  e.preventDefault();
  setSource(state.source === 'local' ? 'online' : 'local');
  els.aiSource.querySelector('[aria-checked="true"]').focus();
});
els.localList.addEventListener('keydown', (e) => {
  const step = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1 }[e.key];
  if (!step) return;
  e.preventDefault();
  const opts = [...els.localList.querySelectorAll('.model-option')];
  const i = opts.indexOf(document.activeElement);
  const next = opts[(i + step + opts.length) % opts.length];
  for (const o of opts) o.tabIndex = o === next ? 0 : -1;
  next.focus();
});
els.providerCard.addEventListener('toggle', () => {
  if (els.providerCard.open && state.source === 'local' && !state.scan && !state.scanningModels) scanLocalModels();
});

els.forgetKey.addEventListener('click', async () => {
  const provider = els.aiProvider.value;
  try {
    await invoke('forget_key', { provider });
    if (prefs.provider === provider) { state.settingsSaved = false; state.keyStore = 'none'; }
    showStatus(`${providerInfo(provider).label} key removed`);
    addLocalLog('AI', `key removed: ${providerInfo(provider).label}`, 'ok');
  } catch (e) {
    reportError('Forget key', e);
  }
  await refreshKeyState();
  renderProvider();
});

els.settingsForm.addEventListener('submit', async (e) => {
  e.preventDefault();
  if (state.source !== 'online') return;
  const provider = els.aiProvider.value;
  const model = els.aiModel.value.trim();
  const baseUrl = els.aiBaseUrl.value.trim();
  const key = els.aiApiKey.value.trim();
  if (!baseUrl) { showStatus('Enter the server address.', true); els.addressBox.open = true; els.aiBaseUrl.focus(); return; }
  if (!model) { showStatus('Choose a model. Load models shows the ones your key can use.', true); els.aiModel.focus(); return; }
  if (!key && (await refreshKeyState()) === 'none' && provider !== 'custom') {
    showStatus('Paste your API key.', true);
    els.aiApiKey.focus();
    return;
  }
  try {
    state.keyStore = await invoke('set_settings', { settings: { provider, model, base_url: baseUrl, api_key: key } });
    savePrefs({ provider, model, baseUrl, serverName: null, source: 'online' });
    pickedByHand = true;
    state.settingsSaved = true;
    els.aiApiKey.value = '';
    dropModelLoad();
    els.providerCard.open = false;
    showStatus(state.keyStore === 'session'
      ? `Using ${model}. The keychain isn't available, so paste the key again next time.`
      : `Using ${model} on ${providerInfo(provider).label}`);
    addLocalLog('AI', `model: ${model} on ${providerInfo(provider).label} (key: ${state.keyStore})`, 'ok');
    els.aiInput.focus();
  } catch (err) {
    reportError('Use this model', err);
  }
  await refreshKeyState();
  renderProvider();
  checkSpeed();
});

// On start, point the core at the last model again. The key comes from the keychain.
async function restoreSettings() {
  if (!prefs.model || !prefs.baseUrl) return;
  try {
    state.keyStore = await invoke('set_settings', {
      settings: { provider: prefs.provider || 'local', model: prefs.model, base_url: prefs.baseUrl, api_key: '' },
    });
    const local = providerInfo(prefs.provider).local || prefs.provider === 'custom';
    state.settingsSaved = local || state.keyStore !== 'none';
  } catch (e) {
    state.settingsSaved = false;
    showStatus(errText(e), true);   // such as a saved key that has to be pasted again
  }
  renderProvider();
  checkSpeed();
}

function initSettings() {
  renderSource();
  syncOnlineForm();
  renderLocalList();
  restoreSettings();
}
