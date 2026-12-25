// Taricha — terminal in the bottom panel.
// The shell runs in a pseudo-terminal in the Rust core (term_* commands,
// term-output events); xterm.js (vendor/xterm) draws it. Only what the user
// types is sent to the shell.
// Uses helpers from state.js: $, el, invoke, errText, tauriEvent, state, addLocalLog.

(function () {
  const S = window.studio;
  const host = $('termHost');
  const list = $('termList');
  const errorEl = $('termError');

  /** @type {{ id: number|null, term: any, fit: any, box: HTMLElement, name: string, ended: boolean }[]} */
  const sessions = [];
  let active = null;
  let opening = false;
  // Output for a shell whose id has not come back from term_open yet: the
  // shell can print its prompt before the call returns.
  const early = new Map();

  const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();
  function theme() {
    return {
      background: css('--bg-panel') || '#120b08',
      foreground: css('--text') || '#e8e6e3',
      cursor: css('--accent') || '#ff8a1f',
      cursorAccent: css('--bg-panel') || '#120b08',
      selectionBackground: 'rgba(255, 138, 31, 0.28)',
      black: '#1b1d21', brightBlack: '#6b6f76',
      red: '#f0607a', brightRed: '#f08a83',
      green: '#6fbf73', brightGreen: '#93d696',
      yellow: '#e8b65a', brightYellow: '#f3cd84',
      blue: '#6aa7e8', brightBlue: '#94c1f0',
      magenta: '#c48be0', brightMagenta: '#d7aaec',
      cyan: '#5fc2c2', brightCyan: '#8ad6d6',
      white: '#d4d2ce', brightWhite: '#ffffff',
    };
  }

  function showError(text) {
    errorEl.textContent = text || '';
    errorEl.hidden = !text;
  }

  const shellName = (path) => (path || 'shell').split(/[\\/]/).pop().replace(/\.exe$/i, '');

  function renderList() {
    list.replaceChildren(...sessions.map((s, i) => el('button', {
      type: 'button', role: 'tab', class: 'term-chip' + (s.ended ? ' is-ended' : ''),
      'aria-selected': String(s === active), title: s.ended ? `${s.name} (ended)` : s.name,
      onclick: () => select(s),
    }, `${s.name}${sessions.length > 1 ? ` ${i + 1}` : ''}`)));
    list.hidden = state.layout.panelTab !== 'terminal' || sessions.length < 2;
    $('termKill').disabled = !active;
  }

  function select(s) {
    active = s;
    for (const o of sessions) o.box.hidden = o !== s;
    renderList();
    requestAnimationFrame(() => { fitActive(); s.term.focus(); });
  }

  function fitActive() {
    if (!active || host.offsetParent === null || host.clientWidth < 20) return;
    try { active.fit.fit(); } catch { /* not laid out yet */ }
  }

  // Half a megabyte that only a terminal needs. `ready`: loaded, or on its way.
  let ready = null;
  const script = (src) => new Promise((done, failed) => {
    document.head.append(el('script', { src, onload: done, onerror: failed }));
  });
  const library = () => (ready ||= script('vendor/xterm/xterm.js').then(() => script('vendor/xterm/addon-fit.js')).catch(() => { ready = null; }));

  async function newTerminal() {
    if (opening) return;
    opening = true;   // before the tab shows: it opens a first shell by itself
    if (state.layout.panelTab !== 'terminal' || !state.layout.log) S.setPanelTab('terminal');
    await library();
    if (!ready) { opening = false; showError('The terminal library did not load.'); return; }
    showError('');
    const box = el('div', { class: 'term-box' });
    host.append(box);
    const term = new window.Terminal({
      theme: theme(),
      fontFamily: css('--mono') || 'monospace',
      fontSize: parseFloat(css('--text-md')) || 13,
      lineHeight: 1.15,
      cursorBlink: true,
      scrollback: 5000,
      allowProposedApi: false,
    });
    const fit = new window.FitAddon.FitAddon();
    term.loadAddon(fit);
    term.open(box);
    const s = { id: null, term, fit, box, name: 'shell', ended: false };
    sessions.push(s);
    select(s);
    try { fit.fit(); } catch { /* sized below */ }

    term.onData((data) => {
      if (s.ended) { closeSession(s); return; }       // any key closes an ended terminal
      if (s.id != null) invoke('term_write', { id: s.id, data }).catch(() => {});
    });
    term.onResize(({ cols, rows }) => {
      if (s.id != null && !s.ended) invoke('term_resize', { id: s.id, cols, rows }).catch(() => {});
    });

    try {
      await listening;   // the first shell starts while the app loads
      const { cols, rows } = term;
      const res = await invoke('term_open', { cwd: state.explorer.root || null, cols, rows });
      if (!sessions.includes(s)) {
        invoke('term_close', { id: res.id }).catch(() => {});   // closed while its shell was starting
      } else {
        s.id = res.id;
        if (term.cols !== cols || term.rows !== rows) invoke('term_resize', { id: s.id, cols: term.cols, rows: term.rows }).catch(() => {});
        for (const chunk of early.get(s.id) || []) deliver(s, chunk);
        s.name = shellName(res.shell);
        addLocalLog('Terminal', `started ${s.name}${state.explorer.root ? ` in ${state.explorer.root}` : ''}`, 'ok');
      }
    } catch (e) {
      const msg = errText(e);
      if (sessions.includes(s)) {
        s.ended = true;
        term.write(`\x1b[31m${msg}\x1b[0m\r\n`);
      }
      showError(/not running inside/.test(msg) ? 'The terminal works in the Taricha app window.' : `Couldn't start a shell: ${msg}`);
    }
    opening = false;
    early.clear();
    renderList();
  }

  function closeSession(s) {
    const i = sessions.indexOf(s);
    if (i < 0) return;
    if (s.id != null && !s.ended) invoke('term_close', { id: s.id }).catch(() => {});
    s.term.dispose();
    s.box.remove();
    sessions.splice(i, 1);
    active = null;
    if (sessions.length) select(sessions[Math.min(i, sessions.length - 1)]);
    else { renderList(); showError(''); }
  }

  // Output from the core: base64 bytes; empty when the shell ended.
  function decode(b64) {
    const text = atob(b64), bytes = new Uint8Array(text.length);
    for (let i = 0; i < text.length; i++) bytes[i] = text.charCodeAt(i);
    return bytes;
  }
  function deliver(s, data) {
    if (data) { s.term.write(decode(data)); return; }
    s.ended = true;
    // The core counts it as open until it is told.
    if (s.id != null) invoke('term_close', { id: s.id }).catch(() => {});
    s.term.write('\r\n\x1b[2mThe shell ended. Press any key to close this terminal.\x1b[0m\r\n');
    renderList();
  }
  const listening = tauriEvent('term-output', (event) => {
    const { id, data } = event.payload || {};
    const s = sessions.find((x) => x.id === id);
    if (s) { deliver(s, data); return; }
    // Not claimed yet: keep it for the terminal that is opening.
    if (opening && early.size < 8) early.set(id, (early.get(id) || []).concat(data));
  }).catch(() => {});

  // Open a shell the first time the Terminal tab is shown.
  function ensure() {
    renderList();
    if (!state.layout.log || state.layout.panelTab !== 'terminal') return;
    if (!sessions.length) newTerminal();
    else requestAnimationFrame(() => { fitActive(); if (active) active.term.focus(); });
  }

  $('termNew').addEventListener('click', newTerminal);
  $('termKill').addEventListener('click', () => { if (active) closeSession(active); });
  document.addEventListener('studio:panel-tab', ensure);
  new ResizeObserver(() => fitActive()).observe(host);
  window.addEventListener('beforeunload', () => {
    for (const s of sessions) if (s.id != null && !s.ended) invoke('term_close', { id: s.id }).catch(() => {});
  });

  document.addEventListener('studio:text-size', () => { for (const s of sessions) s.term.options.fontSize = parseFloat(css('--text-md')) || 13; fitActive(); });
  S.newTerminal = newTerminal;
  renderList();
  ensure();
  if (!prefs.loadLate) library();
})();
