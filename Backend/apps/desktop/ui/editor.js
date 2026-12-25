// Taricha — the text editor at the left of the workspace, for
// scripts, notes and tables, and the window that replaces text in all files.
// The core reads and saves (versions.rs) and keeps the version before each save.
// Uses helpers from state.js, views.js (baseOf) and files.js (S.ask).

(function () {
  const S = window.studio;
  const view = $('editorView'), tabs = $('editorTabs'), body = $('editorBody'), lines = $('editorLines'), where = $('editorWhere');
  const bar = $('editorFind'), look = $('findText'), other = $('replaceText'), matchCase = $('findCase'), count = $('findCount');
  const lineHigh = () => parseFloat(getComputedStyle(lines).lineHeight) || 20;
  const TEXT = /\.(py|pyw|txt|md|markdown|csv|tsv|json|ipynb|ya?ml|toml|ini|cfg|conf|js|mjs|ts|tsx|jsx|css|html?|xml|svg|rs|c|cc|cpp|h|hpp|cs|java|ino|lua|sh|bat|ps1|gd|tscn|tres|godot|scad|m|sci|sce|mo|tcl|tk|cir|sp|spice|net|inp|lmp|lammps|in|gcode|nc|ngc|qasm|r|jl|sql|log|obj|dxf|step|stp|ifc|kicad_pcb|kicad_sch|kicad_pro|gbr|xyz|glsl|vert|frag|csl)$/i;
  const open = [];             // { root, path, node, saved, stamp, dot: its tab says that it isn't saved }
  let now = null;

  const dirty = (t) => t.node.value !== t.saved;
  const byPath = (path) => open.find((t) => t.path === path);

  /*── Tabs ──*/
  function draw() {
    view.hidden = !now;
    $('stage').classList.toggle('has-editor', Boolean(now));
    tabs.replaceChildren(...open.map((t) => el('span', { class: `editor-tab${t === now ? ' is-on' : ''}` },
      el('button', { type: 'button', role: 'tab', 'aria-selected': String(t === now), title: t.path, onclick: () => pick(t) }, baseOf(t.path), dirty(t) ? el('span', { class: 'editor-dot', title: 'Not saved yet' }, ' ●') : null),
      el('button', { type: 'button', class: 'chip-x', 'aria-label': `Close ${baseOf(t.path)}`, onclick: () => close(t) }, '×'))));
    for (const t of open) { t.node.hidden = t !== now; t.dot = dirty(t); }
    $('editorSave').disabled = !now || !dirty(now);
    number();
    place();
  }
  function pick(t) { now = t; draw(); t.node.focus(); lines.scrollTop = t.node.scrollTop; document.dispatchEvent(new CustomEvent('studio:edit', { detail: t.path })); if (!bar.hidden) seek(0); }
  let shown = 0;
  function number() {
    const n = now ? now.node.value.split('\n').length : 0;
    if (n !== shown) { shown = n; lines.textContent = Array.from({ length: n }, (_, i) => i + 1).join('\n'); }
    if (now) lines.scrollTop = now.node.scrollTop;
  }
  function place() {
    if (!now) return;
    const before = now.node.value.slice(0, now.node.selectionEnd), line = before.split('\n').length;
    where.textContent = `Line ${line}, column ${before.length - before.lastIndexOf('\n')}`;
  }

  /*── Open, save, close ──*/
  async function openFile(path, line = 0) {
    let t = byPath(path);
    if (!t) {
      const root = state.explorer.root;
      let got;
      try { got = await invoke('text_open', { root, path }); } catch (e) { S.showStatus(errText(e), true); return false; }
      t = byPath(path) || add(root, path, got.text, got.stamp);
    }
    if (!$('diffView').hidden) $('diffClose').click();
    pick(t);
    if (line) toLine(t, line);
    return true;
  }
  function add(root, path, text, stamp) {
    const node = el('textarea', { class: 'editor-text', spellcheck: 'false', wrap: 'off', autocomplete: 'off', 'aria-label': `Text of ${baseOf(path)}` });
    node.value = text;
    node.setSelectionRange(0, 0);   // WebKit starts at the end
    const t = { root, path, node, saved: node.value, stamp };
    node.addEventListener('input', () => {
      if (dirty(t) !== t.dot) draw(); else number();
      place();
      keepDrafts();
      document.dispatchEvent(new CustomEvent('studio:typed', { detail: t.path }));
    });
    node.addEventListener('scroll', () => { lines.scrollTop = node.scrollTop; band(); });
    for (const e of ['keyup', 'click']) node.addEventListener(e, place);
    node.addEventListener('keydown', (e) => {
      if (e.ctrlKey || e.altKey || e.metaKey) return;
      if (e.key === 'Tab' && !e.shiftKey) { e.preventDefault(); insert('    '); }   // Shift+Tab leaves the text
      if (e.key === 'Enter') {
        // The next line starts where this one does.
        const at = node.value.lastIndexOf('\n', node.selectionStart - 1) + 1;
        const indent = node.value.slice(at, node.selectionStart).match(/^[ \t]*/)[0];
        if (indent) { e.preventDefault(); insert(`\n${indent}`); }
      }
    });
    body.append(node);
    open.push(t);
    return t;
  }
  // As if it was typed, so Ctrl+Z takes it back.
  function insert(text) {
    const node = now.node;
    node.focus();
    if (!document.execCommand('insertText', false, text)) {
      node.setRangeText(text, node.selectionStart, node.selectionEnd, 'end');
      node.dispatchEvent(new Event('input'));
    }
  }
  function toLine(t, line) {
    const all = t.node.value.split('\n'), n = Math.min(line, all.length);
    const at = all.slice(0, n - 1).join('\n').length + (n > 1 ? 1 : 0);
    t.node.focus();
    t.node.setSelectionRange(at, at + all[n - 1].length);
    t.node.scrollTop = Math.max(0, (n - 6) * lineHigh());
    t.node.scrollLeft = 0;
    place();
  }

  async function save(t = now, seen = t && t.stamp) {
    if (!t || t.saving) return false;
    const text = t.node.value;
    t.saving = true;
    try {
      t.stamp = await invoke('text_save', { root: t.root, path: t.path, text, seen });
      t.saved = text;
    } catch (e) {
      t.saving = false;
      if (errText(e) !== 'CHANGED') { reportError(`Save ${baseOf(t.path)}`, e); return false; }
      return new Promise((done) => S.ask({
        title: `${baseOf(t.path)} was changed by another program`, ok: 'Save mine', closed: () => done(false),
        text: 'You can save your text over it. The other version stays in the Timeline. Or load the other version, which drops what you typed.',
        run: async () => { done(await save(t, '')); },
        other: { label: 'Load the other', run: async () => { await reload(t); done(false); } },
      }));
    }
    t.saving = false;
    S.showStatus(`Saved ${baseOf(t.path)}`);
    draw();
    keepDrafts();
    const folder = parentOf(t.path);
    if (state.explorer.listings.has(folder)) loadListing(folder);
    document.dispatchEvent(new CustomEvent('studio:saved', { detail: t.path }));
    return true;
  }
  async function reload(t) {
    const got = await invoke('text_open', { root: t.root, path: t.path });
    const at = t.node.selectionStart, top = t.node.scrollTop;
    t.node.value = got.text;
    t.saved = t.node.value;
    t.stamp = got.stamp;
    t.node.setSelectionRange(at, at);
    t.node.scrollTop = top;
    draw();
    keepDrafts();
  }
  function drop(t) {
    const i = open.indexOf(t);
    open.splice(i, 1);
    t.node.remove();
    if (now === t) now = open[i] || open[i - 1] || null;
    draw();
    keepDrafts();
    if (now) now.node.focus(); else bar.hidden = true;
  }
  function close(t = now) {
    if (!t) return;
    if (!dirty(t)) { drop(t); return; }
    pick(t);
    S.ask({ title: `Save ${baseOf(t.path)}?`, text: 'You changed it and haven\'t saved yet.', ok: 'Save', run: async () => { if (await save(t)) drop(t); }, other: { label: 'Don\'t save', run: async () => drop(t) } });
  }

  // What isn't saved yet is there again when Taricha opens the next time.
  let timer = 0;
  function keepDrafts() {
    clearTimeout(timer);
    timer = setTimeout(() => {
      const all = open.filter(dirty).map((t) => ({ root: t.root, path: t.path, text: t.node.value, saved: t.saved, stamp: t.stamp }));
      try { localStorage.setItem('studio.drafts', JSON.stringify(all)); } catch { S.showStatus('The text is too long to keep without saving. Save it with Ctrl+S.', true); }
    }, 400);
  }
  try {
    for (const d of JSON.parse(localStorage.getItem('studio.drafts') || '[]')) {
      now = add(d.root, d.path, d.saved, d.stamp);
      now.node.value = d.text;
    }
  } catch { /* nothing to bring back */ }

  // Another program changed an open file: show its text, unless the user typed something here.
  async function check() {
    for (const root of new Set(open.map((t) => t.root))) {
      const mine = open.filter((t) => t.root === root);
      const stamps = await invoke('text_stamps', { root, paths: mine.map((t) => t.path) }).catch(() => null) || [];
      mine.forEach((t, i) => { if (stamps[i] && stamps[i] !== t.stamp && !dirty(t) && !t.saving) reload(t).catch(() => {}); });
    }
  }
  window.addEventListener('focus', check);

  /*── Find and replace in the open file ──*/
  const escape = (s) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const words = () => (look.value ? new RegExp(escape(look.value), matchCase.checked ? 'g' : 'gi') : null);
  const hits = () => { const w = words(); return now && w ? [...now.node.value.matchAll(w)].map((m) => [m.index, m.index + m[0].length]) : []; };
  // way: 1 the next one, -1 the one before, 0 the one at the cursor or after it.
  function seek(way) {
    const all = hits(), node = now && now.node;
    if (!all.length) { count.textContent = look.value ? 'Not found' : ''; foundLine = 0; band(); return; }
    const at = node.selectionStart, end = node.selectionEnd;
    let i = way < 0 ? all.findLastIndex(([, b]) => b <= at) : all.findIndex(([a]) => a >= (way ? Math.max(end, at + 1) : at));
    if (i < 0) i = way < 0 ? all.length - 1 : 0;
    node.setSelectionRange(...all[i]);
    const line = node.value.slice(0, all[i][0]).split('\n').length;
    const h = lineHigh();
    if (line * h < node.scrollTop + h || line * h > node.scrollTop + node.clientHeight - h) node.scrollTop = Math.max(0, (line - 6) * h);
    foundLine = line;
    band();
    count.textContent = `${i + 1} of ${all.length}`;
    place();
  }
  // The line of what was found: the text box itself doesn't show it while the user types above.
  let foundLine = 0;
  function band() {
    const mark = $('editorBand');
    mark.hidden = bar.hidden || !foundLine || !now;
    if (!mark.hidden) mark.style.transform = `translateY(${6 + (foundLine - 1) * lineHigh() - now.node.scrollTop}px)`;
  }
  function find(replace = false) {
    if (!now) return false;
    const picked = now.node.value.slice(now.node.selectionStart, now.node.selectionEnd);
    bar.hidden = false;
    if (picked && !picked.includes('\n')) look.value = picked;
    (replace && look.value ? other : look).focus();
    look.select();
    seek(0);
    return true;
  }
  function replaceOne() {
    const { selectionStart: a, selectionEnd: b } = now.node;
    if (hits().some(([x, y]) => x === a && y === b)) { insert(other.value); }
    seek(0);
    other.focus();
  }
  function replaceEvery() {
    const n = hits().length;
    if (!n) return;
    const text = now.node.value.replace(words(), () => other.value);
    now.node.focus();
    now.node.select();
    insert(text);
    foundLine = 0;
    band();
    count.textContent = `${n} replaced`;
  }
  look.addEventListener('input', () => seek(0));
  matchCase.addEventListener('change', () => seek(0));
  bar.addEventListener('submit', (e) => { e.preventDefault(); if (document.activeElement === other) replaceOne(); else seek(1); });
  $('findNext').addEventListener('click', () => seek(1));
  $('findBack').addEventListener('click', () => seek(-1));
  $('replaceOne').addEventListener('click', replaceOne);
  $('replaceEvery').addEventListener('click', replaceEvery);
  const shut = () => { bar.hidden = true; band(); if (now) now.node.focus(); };
  $('findClose').addEventListener('click', shut);
  view.addEventListener('keydown', (e) => { if (e.key === 'Escape' && !bar.hidden) { e.preventDefault(); shut(); } });

  /*── Replace in all files ──*/
  // First what it would change, then the click that does it.
  function replaceAll() {
    const root = state.explorer.root;
    if (!root) return;
    const input = (id, value = '') => { const i = el('input', { id, type: 'text', spellcheck: 'false', autocomplete: 'off' }); i.value = value; return i; };
    const from = input('allFind', look.value), to = input('allReplace', other.value);
    const same = el('input', { type: 'checkbox' });
    const list = el('ul', { class: 'replace-list', 'aria-label': 'Files with this text' }), says = el('p', { class: 'hint', role: 'status' });
    let places = [], turn = 0, wait = 0;
    const chosen = new Set();
    const total = () => { const n = places.filter((p) => chosen.has(p.path)); says.textContent = !from.value ? 'Type what to look for.' : !places.length ? 'Nothing found.' : `${n.reduce((s, p) => s + p.count, 0)} places in ${n.length} files will change.`; };
    async function search() {
      const mine = ++turn;
      if (!from.value) { places = []; list.replaceChildren(); total(); return; }
      says.textContent = 'Looking…';
      try {
        const got = await invoke('replace_places', { root, find: from.value, case: same.checked });
        if (mine !== turn) return;
        places = got;
        chosen.clear();
        for (const p of got) chosen.add(p.path);
        list.replaceChildren(...got.slice(0, 200).map((p) => {
          const box = el('input', { type: 'checkbox', onchange: () => { if (box.checked) chosen.add(p.path); else chosen.delete(p.path); total(); } });
          box.checked = true;
          return el('li', {}, el('label', { title: p.path }, box, el('strong', {}, p.path.slice(root.length + 1)), el('span', { class: 'hint' }, ` ${p.count}`)), p.lines.map(([n, line]) => el('code', {}, `${n}: ${line}`)));
        }));
        if (got.length > 200) list.append(el('li', { class: 'hint' }, `and ${got.length - 200} more files`));
        total();
      } catch (e) { if (mine === turn) { places = []; list.replaceChildren(); says.textContent = errText(e); } }
    }
    const later = () => { clearTimeout(wait); turn += 1; wait = setTimeout(search, 150); };
    from.addEventListener('input', later);
    same.addEventListener('change', later);
    S.ask({
      title: 'Replace in all files', ok: 'Replace', focus: from,
      body: [el('div', { class: 'field-row' }, el('label', { for: 'allFind' }, 'Find'), from), el('div', { class: 'field-row' }, el('label', { for: 'allReplace' }, 'Replace with'), to), el('label', { class: 'conn-check' }, same, 'Capital letters have to match'), says, list],
      run: async () => {
        clearTimeout(wait);
        await search();
        const paths = places.filter((p) => chosen.has(p.path)).map((p) => p.path);
        if (!paths.length) throw new Error('There is nothing to replace');
        const unsaved = open.find((t) => dirty(t) && paths.includes(t.path));
        if (unsaved) throw new Error(`Save ${baseOf(unsaved.path)} first. It has changes that aren't saved`);
        const args = { root, paths, find: from.value, to: to.value, case: same.checked };
        let done = await invoke('replace_do', args);
        const after = () => { check(); document.dispatchEvent(new CustomEvent('studio:saved', { detail: null })); };
        after();
        S.showStatus(`Replaced in ${done.length} files. Ctrl+Z takes it back`);
        S.did(`replacing "${args.find}"`,
          async () => { for (const d of done) await invoke('version_restore', { root, path: d.path, id: d.before }); after(); },
          async () => { done = await invoke('replace_do', args); after(); });
      },
    });
    if (from.value) search(); else total();
  }

  /*── Its width, beside the apps ──*/
  const edge = $('editorEdge');
  const wide = (w) => { const all = $('stage').clientWidth, n = Math.round(clamp(w, 260, all - 260)); $('stage').style.setProperty('--editor-w', `${n}px`); return n; };
  if (Number.isFinite(prefs.editorW)) $('stage').style.setProperty('--editor-w', `${prefs.editorW}px`);
  edge.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    const start = view.offsetWidth;
    let w = start;
    pull(e, edge, (ev) => { w = wide(start + ev.clientX - e.clientX); }, () => savePrefs({ editorW: w }));
  });
  edge.addEventListener('keydown', (e) => {
    const by = { ArrowLeft: -16, ArrowRight: 16 }[e.key];
    if (by) { e.preventDefault(); savePrefs({ editorW: wide(view.offsetWidth + by) }); }
  });

  $('editorSave').addEventListener('click', () => save());
  $('editorFindOpen').addEventListener('click', () => (bar.hidden ? find() : shut()));

  S.editor = {
    open: openFile, save: () => save(), find, replaceAll, check, close: () => close(),
    fits: (name) => TEXT.test(name),
    active: () => now && now.path,
    text: (path) => { const t = byPath(path); return t ? t.node.value : null; },
    // A file got another name, or is gone.
    moved(from, to) {
      for (const t of open) if (t.path === from || t.path.startsWith(`${from}/`) || t.path.startsWith(`${from}\\`)) t.path = to + t.path.slice(from.length);
      draw();
      keepDrafts();
    },
    gone(path) { for (const t of [...open]) if ((t.path === path || t.path.startsWith(`${path}/`) || t.path.startsWith(`${path}\\`)) && !dirty(t)) drop(t); },
  };
  draw();
})();
