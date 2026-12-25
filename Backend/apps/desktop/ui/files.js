// Taricha — the File menu's work on the project folder: new
// files and folders, adding, copying, renaming, deleting, converting, searching
// and packing. The core (project.rs) does it, on a click here only, and only
// inside the folder open in the Explorer. Uses helpers from state.js and views.js.

(function () {
  const S = window.studio;
  const ex = state.explorer;
  const input = $('fileSearch'), results = $('fileResults');

  /*── Which file, which folder ──*/
  const root = () => { const top = ex.root && ex.listings.get(ex.root); return top && top.entries ? ex.root : null; };
  function entryOf(path) {
    for (const l of ex.listings.values()) { const e = l.entries && l.entries.find((x) => x.path === path); if (e) return e; }
    return found.find((h) => h.path === path) || null;
  }
  // What the user picked: the row that was clicked, or all rows that are marked.
  const marked = ex.marked;
  const many = (e) => {
    const all = e && !marked.has(e.path) ? [e] : [...marked].map(entryOf).filter(Boolean);
    // What is in a folder that is marked too goes with the folder.
    return all.filter((x) => !all.some((f) => f.is_dir && f !== x && within(x.path, f.path)));
  };
  const within = (p, f) => p === f || p.startsWith(`${f}/`) || p.startsWith(`${f}\\`);
  const called = (list) => (list.length === 1 ? list[0].name || baseOf(list[0]) : `${list.length} files`);
  const rowsNow = () => [...(els.fileTree.hidden ? results : els.fileTree).querySelectorAll('.tree-row')];
  let anchor = null;
  function drawMarks() { for (const r of rowsNow()) { r.classList.toggle('is-marked', marked.has(r.dataset.key)); r.classList.toggle('is-cut', Boolean(ex.cut && ex.cut.has(r.dataset.key))); } }
  /** A click on a row. True when it only marked: Ctrl adds or takes away, Shift goes from the last one to here. */
  function mark(ev, e) {
    const more = ev.ctrlKey || ev.metaKey;
    if (ev.shiftKey && anchor) {
      const keys = rowsNow().map((r) => r.dataset.key), a = keys.indexOf(anchor), b = keys.indexOf(e.path);
      if (!more) marked.clear();
      if (a >= 0) for (const k of keys.slice(Math.min(a, b), Math.max(a, b) + 1)) marked.add(k);
    } else {
      if (more && marked.has(e.path)) marked.delete(e.path); else { if (!more) marked.clear(); marked.add(e.path); }
      anchor = e.path;
    }
    drawMarks();
    if (marked.size > 1) S.showStatus(`${marked.size} picked`);
    return more || (ev.shiftKey && marked.size > 1);
  }
  document.addEventListener('studio:folder', () => { marked.clear(); anchor = null; });
  const chosen = () => (root() && ex.selected) || null;
  // New things go into a folder that was clicked, else beside the chosen file.
  const folderFor = (e) => (!e ? root() : e.is_dir ? e.path : parentOf(e.path));
  const shortOf = (path) => (path === root() ? baseOf(path) || path : path.slice(root().length).replace(/^[\\/]/, ''));

  /** Show the folder's new content, and pick one of its files. */
  async function show(folder, path) {
    for (let f = folder; f && f !== ex.root && f.startsWith(ex.root); f = parentOf(f)) {
      ex.expanded.add(f);
      if (f !== folder && !ex.listings.has(f)) loadListing(f);
    }
    await loadListing(folder);
    if (!path) return;
    const e = entryOf(path);
    marked.clear();
    if (e) { marked.add(path); anchor = path; }
    if (e && !e.is_dir) { ex.selected = e; document.dispatchEvent(new CustomEvent('studio:file', { detail: e })); }
    renderExplorer();
    const row = [...els.fileTree.querySelectorAll('[data-key]')].find((n) => n.dataset.key === path);
    if (row) { row.scrollIntoView({ block: 'nearest' }); row.focus({ preventScroll: true }); }
  }
  /** What is gone or has another name is no longer known. */
  function forget(path) {
    const gone = (p) => within(p, path);
    for (const p of [...marked]) if (gone(p)) marked.delete(p);
    for (const p of [...ex.listings.keys()]) if (gone(p)) ex.listings.delete(p);
    for (const p of [...ex.expanded]) if (gone(p)) ex.expanded.delete(p);
    if (ex.selected && gone(ex.selected.path)) { ex.selected = null; document.dispatchEvent(new CustomEvent('studio:file', { detail: null })); }
  }
  /** Something changed on the disk: read these folders again, if they are in the list. */
  const reread = (at, folders) => Promise.all([...new Set(folders)].map((f) => (ex.root === at && ex.listings.has(f) ? loadListing(f) : null)));
  /*── Steps for Undo ──*/
  // To the bin and back. Each path keeps the place in the bin it went to.
  const bins = new Map();
  async function toBin(at, paths) {
    try {
      for (const path of paths) {
        bins.set(path, await invoke('file_trash', { root: at, path }));
        forget(path);
        S.editor.gone(path);
      }
    } finally { reread(at, paths.map(parentOf)); }
  }
  async function fromBin(at, paths) {
    try { for (const path of paths) await invoke('file_untrash', { root: at, path, from: bins.get(path) || '' }); }
    finally { reread(at, paths.map(parentOf)); }
  }
  const made = (at, label, paths) => S.did(label, () => toBin(at, paths), () => fromBin(at, paths));
  /** `pairs`: [where it was, where it goes]. */
  async function moveThese(at, pairs) {
    try {
      for (const [path, to] of pairs) {
        // The same name in other letters is taken by the file itself: that is a rename.
        if (parentOf(path) === parentOf(to)) await invoke('file_rename', { root: at, path, name: baseOf(to) });
        else await invoke('file_move', { root: at, path, to });
        forget(path);
        S.editor.moved(path, to);
      }
    } finally { reread(at, pairs.flat().map(parentOf)); }
  }
  const moved = (at, label, pairs) => S.did(label, () => moveThese(at, pairs.map(([a, b]) => [b, a]).reverse()), () => moveThese(at, pairs));

  /*── Cut, copy, paste ──*/
  let clip = null;   // { root, paths, cut }
  function take(cut) {
    const list = many();
    if (!list.length) { S.showStatus('Pick a file in the Explorer first.', true); return; }
    clip = { root: root(), paths: list.map((e) => e.path), cut };
    ex.cut = cut ? new Set(clip.paths) : null;
    drawMarks();
    S.showStatus(`${cut ? 'Cut' : 'Copied'} ${called(list)}. Click a folder and paste`);
  }
  async function paste() {
    if (!clip || !root()) return;
    const at = root(), last = [...marked].map(entryOf).filter(Boolean).at(-1), { paths } = clip;
    // Beside the folder that was copied, not into itself.
    const folder = folderFor(last && last.is_dir && paths.includes(last.path) ? { path: last.path } : last);
    if (!clip.cut || clip.root !== at) { addThese(folder, paths); return; }
    clip = null;
    ex.cut = null;
    const pairs = [];
    await attempt('Move', async () => {
      for (const path of paths) {
        const to = await invoke('file_move_into', { root: at, folder, path });
        if (to === path) continue;
        pairs.push([path, to]);
        forget(path);
        S.editor.moved(path, to);
      }
    });
    drawMarks();
    if (!pairs.length) return;
    moved(at, `moving ${called(pairs.map((p) => p[1]))}`, pairs);
    await reread(at, pairs.map((p) => parentOf(p[0])));
    await show(folder, pairs[0][1]);
    S.showStatus(`Moved ${called(pairs.map((p) => p[1]))} to ${shortOf(folder)}`);
  }

  async function attempt(what, fn) {
    try { return await fn(); } catch (e) { reportError(what, e); return undefined; }
  }

  /*── A small window with fields ──*/
  // `run` gets the values. When it fails, the window stays and says why.
  // `other`: a second thing to do, { label, run }. `closed` is told when nothing was done.
  function ask({ title, text, body = [], ok, run, focus, select, other, closed, no = 'Cancel' }) {
    let did = false;
    const problem = el('p', { class: 'inline-error', role: 'alert', hidden: true });
    const go = el('button', { type: 'submit', class: 'button primary' }, ok);
    const cancel = el('button', { type: 'button', class: 'button', onclick: () => dialog.close() }, no);
    const second = other ? el('button', { type: 'button', class: 'button', onclick: () => go2(other.run) }, other.label) : null;
    const form = el('form', {}, el('h2', { id: 'askTitle' }, title), text ? el('p', {}, text) : null, ...body, problem, el('div', { class: 'conn-foot' }, go, second, cancel));
    const dialog = el('dialog', { class: 'dialog conn-dialog', 'aria-labelledby': 'askTitle' }, form);
    form.addEventListener('submit', (e) => { e.preventDefault(); go2(run); });
    async function go2(fn) {
      if (go.disabled) return;
      go.disabled = true;
      problem.hidden = true;
      try { await fn(dialog); did = true; dialog.close(); } catch (err) { problem.textContent = errText(err); problem.hidden = false; go.disabled = false; focus?.focus(); }
    }
    dialog.addEventListener('close', () => { dialog.remove(); if (!did) closed?.(); });
    document.body.append(dialog);
    dialog.showModal();
    (focus || go).focus();
    select?.();
    return dialog;
  }
  const field = (label, control) => { control.id ||= `ask-${label.replace(/\W/g, '')}`; return el('div', { class: 'field-row' }, el('label', { for: control.id }, label), control); };
  const textBox = (value = '') => { const i = el('input', { type: 'text', spellcheck: 'false', autocomplete: 'off' }); i.value = value; return i; };

  /*── New ──*/
  let starters = null;
  async function newFile(e, wanted = '') {
    const folder = folderFor(e);
    if (!folder) return openFirst();
    starters = starters?.length ? starters : await attempt('New file', () => invoke('file_starters')) || [];
    const kinds = [['.py', 'Python script'], ['.txt', 'Text file'], ['.md', 'Notes (Markdown)'], ['.csv', 'Table (CSV)'], ['', 'Other: type the ending yourself']];
    const byApp = new Map();
    for (const s of starters) { const app = s.app ? toolName(s.app) : 'Any spreadsheet'; byApp.set(app, [...(byApp.get(app) || []), s]); }
    const kind = el('select', {},
      el('optgroup', { label: 'Empty file' }, kinds.map(([end, label]) => el('option', { value: end }, label))),
      [...byApp].map(([app, list]) => el('optgroup', { label: `Ready to use: ${app}` }, list.map((s) => el('option', { value: `=${s.id}` }, `${app}: ${s.label}`)))));
    const name = textBox();
    let own = false;
    name.addEventListener('input', () => { own = true; });
    const starter = () => (kind.value[0] === '=' ? starters.find((s) => s.id === kind.value.slice(1)) : null);
    const suggest = () => { if (!own) name.value = starter() ? starter().file : `new${kind.value}`; };
    const stem = () => name.setSelectionRange(0, name.value.includes('.') ? name.value.indexOf('.') : name.value.length);
    if (wanted === '=') kind.value = `=${(starters.find((s) => connectedTools().some((t) => t.id === s.app)) || starters[0] || {}).id}`;
    for (const e of ['input', 'change', 'blur']) kind.addEventListener(e, suggest);   // WebKit may tell only when the list loses the keyboard
    suggest();
    ask({
      title: wanted ? 'New file from a template' : 'New file', text: `It goes in ${shortOf(folder)}.`, ok: 'Make the file',
      body: [field('Type', kind), field('Name', name)], focus: wanted ? kind : name, select: stem,
      run: async () => {
        const s = starter();
        let n = name.value.trim();
        if (!s && kind.value && n && !n.includes('.')) n += kind.value;
        const path = await invoke('file_new', { root: root(), folder, name: n, starter: s ? s.id : '' });
        S.showStatus(`Made ${baseOf(path)}`);
        made(root(), `making ${baseOf(path)}`, [path]);
        await show(folder, path);
        if (!s && S.editor.fits(path)) S.editor.open(path);
      },
    });
  }
  function newFolder(e) {
    const folder = folderFor(e);
    if (!folder) return openFirst();
    const name = textBox();
    ask({
      title: 'New folder', text: `It goes in ${shortOf(folder)}.`, ok: 'Make the folder', body: [field('Name', name)], focus: name,
      run: async () => {
        const path = await invoke('folder_new', { root: root(), folder, name: name.value });
        made(root(), `making ${baseOf(path)}`, [path]);
        S.showStatus(`Made ${baseOf(path)}`);
        show(folder, path);
      },
    });
  }
  async function newProject() {
    // Beside the open project; from a home folder or with none open, in Documents.
    const places = await listPlaces();
    const beside = root() && !places.some((p) => p.path === root()) && parentOf(root());
    const name = textBox(), where = textBox(beside || (places.find((p) => p.name === 'Documents') || places[0] || {}).path || '');
    const git = el('input', { type: 'checkbox' });
    const pick = el('button', { type: 'button', class: 'button', onclick: async () => { const p = await choose('folder', where.value); if (p) where.value = p; } }, 'Choose…');
    where.id = 'ask-where';
    ask({
      title: 'New project', text: 'You get a folder with places for models, code, drawings and exports.', ok: 'Make the project', focus: name,
      body: [field('Name', name), el('div', { class: 'field-row' }, el('label', { for: 'ask-where' }, 'Put it in'), el('div', { class: 'ask-pair' }, where, pick)),
        el('label', { class: 'conn-check' }, git, 'Keep versions of it with source control')],
      run: async () => {
        const path = await invoke('project_new', { parent: await invoke('path_here', { path: where.value }), name: name.value });
        await S.openFolder(path);
        S.setSideView('explorer');
        S.showStatus(`Made the project ${baseOf(path)}`);
        if (git.checked) attempt('Source control', () => invoke('scm_init', { path }));
      },
    });
  }
  function openFirst() {
    if (ex.root && ex.listings.get(ex.root) === 'loading') { S.showStatus('Still reading the folder. Try again in a moment.', true); return; }
    S.showStatus('Open a folder first.', true);
    openFolder();
  }

  /*── A window to choose a folder or files ──*/
  let placeList = null;
  const listPlaces = async () => (placeList ||= await invoke('places').catch(() => null)) || [];
  /** Resolves with a folder's path, with a list of paths, or with null. */
  function choose(what, start) {
    return new Promise((done) => {
      const files = what === 'files';
      let here = '', turn = 0;
      const marked = new Set();
      const path = el('input', { type: 'text', spellcheck: 'false', autocomplete: 'off', 'aria-label': 'Folder path' });
      const list = el('ul', { class: 'tree pick-list', 'aria-label': files ? 'Files and folders' : 'Folders' });
      const side = el('div', { class: 'pick-places' });
      const ok = el('button', { type: 'button', class: 'button primary', onclick: () => finish() });
      const problem = el('p', { class: 'inline-error', role: 'alert', hidden: true });
      const finish = () => { done(files ? [...marked] : here); dialog.close(); };
      const label = () => { ok.textContent = files ? (marked.size ? `Add ${marked.size}` : 'Add') : 'Open this folder'; ok.disabled = files ? !marked.size : !here; };
      async function go(to) {
        const mine = ++turn;
        try {
          const real = await invoke('path_here', { path: to });
          const entries = await invoke('list_dir', { path: real });
          if (mine !== turn) return;
          here = real;
          path.value = real;
          problem.hidden = true;
          up.disabled = !parentOf(real);
          const shown = entries.filter((e) => files || e.is_dir);
          list.replaceChildren(...(shown.length ? shown.map(row) : [el('li', { class: 'tree-note' }, files ? 'Empty folder' : 'No folders in here')]));
          list.scrollTop = 0;
        } catch (e) {
          if (mine !== turn) return;
          problem.textContent = `${errText(e)}.`;
          problem.hidden = false;
        }
        label();
      }
      function row(e) {
        const mark = () => { if (marked.has(e.path)) marked.delete(e.path); else marked.add(e.path); b.setAttribute('aria-pressed', String(marked.has(e.path))); label(); };
        const b = el('button', { type: 'button', class: 'tree-row', title: e.path, 'aria-pressed': files && !e.is_dir ? String(marked.has(e.path)) : null, onclick: () => (e.is_dir ? go(e.path) : mark()) },
          svgIcon(e.is_dir ? ICON_FOLDER : ICON_FILE, 'tree-icon'), el('span', { class: 'tree-name' }, e.name), e.is_dir ? null : el('span', { class: 'tree-size' }, formatSize(e.size)));
        // A whole folder can be added too: its own button, since a click opens it.
        const whole = files && e.is_dir ? el('button', { type: 'button', class: 'text-button pick-whole', 'aria-label': `Add the folder ${e.name}`, 'aria-pressed': String(marked.has(e.path)), onclick: () => {
          if (marked.has(e.path)) marked.delete(e.path); else marked.add(e.path);
          whole.setAttribute('aria-pressed', String(marked.has(e.path)));
          whole.textContent = marked.has(e.path) ? '✓ Chosen' : 'Choose';
          label();
        } }, marked.has(e.path) ? '✓ Chosen' : 'Choose') : null;
        return el('li', { class: 'pick-row' }, b, whole);
      }
      const up = el('button', { type: 'button', class: 'button', onclick: () => { const p = parentOf(here); if (p) go(p); } }, 'Up');
      const bar = el('form', { class: 'pick-bar' }, up, path, el('button', { type: 'submit', class: 'button' }, 'Go'));
      bar.addEventListener('submit', (e) => { e.preventDefault(); go(path.value); });
      const dialog = el('dialog', { class: 'dialog pick-dialog', 'aria-labelledby': 'pickTitle' },
        el('h2', { id: 'pickTitle' }, files ? 'Choose files to add' : 'Choose a folder'), bar, problem, el('div', { class: 'pick-body' }, side, list),
        el('div', { class: 'conn-foot' }, ok, el('button', { type: 'button', class: 'button', onclick: () => dialog.close() }, 'Cancel')));
      dialog.addEventListener('close', () => { turn += 1; dialog.remove(); done(null); });
      document.body.append(dialog);
      label();
      dialog.showModal();
      listPlaces().then((all) => {
        side.replaceChildren(...all.map((p) => el('button', { type: 'button', class: 'tree-row', title: p.path, onclick: () => go(p.path) }, svgIcon(ICON_FOLDER, 'tree-icon'), el('span', { class: 'tree-name' }, p.name))));
        if (!turn) go(start || all[0]?.path || '/');
      });
      if (start) go(start);
      path.focus();
    });
  }
  async function openFolder() {
    const p = await choose('folder', root() || prefs.folder || '');
    if (!p) return;
    S.openFolder(p);
    S.setSideView('explorer');
  }

  /*── Add, copy, rename, delete ──*/
  async function addThese(folder, sources) {
    const at = root();
    S.showStatus(`Adding ${sources.length === 1 ? baseOf(sources[0]) : `${sources.length} files`}…`);
    const added = await attempt('Add files', () => invoke('files_add', { root: at, folder, sources }));
    if (added) made(at, `adding ${called(added)}`, added);
    await show(folder, added && added[0]);
    if (added) S.showStatus(`Added ${called(added)} to ${shortOf(folder)}`);
  }
  let from = '';   // where the last files came from
  async function addFiles(e) {
    const folder = folderFor(e);
    if (!folder) return openFirst();
    const sources = await choose('files', from);
    if (!sources || !sources.length) return;
    from = parentOf(sources[0]) || '';
    addThese(folder, sources);
  }
  async function duplicate(e) {
    const at = root(), paths = [];
    await attempt('Duplicate', async () => { for (const x of many(e)) paths.push(await invoke('file_copy', { root: at, path: x.path })); });
    if (!paths.length) return;
    made(at, `making ${called(paths)}`, paths);
    await reread(at, paths.map(parentOf));
    S.showStatus(`Made ${called(paths)}`);
    show(parentOf(paths[0]), paths[0]);
  }
  function rename(e) {
    const name = textBox(e.name);
    ask({
      title: `Rename ${e.is_dir ? 'folder' : 'file'}`, ok: 'Rename', body: [field('Name', name)], focus: name,
      text: S.connections.uses(e.path) ? 'A connection works with it. Choose the file there again after you rename it.' : null,
      select: () => name.setSelectionRange(0, e.is_dir || e.name.lastIndexOf('.') < 1 ? e.name.length : e.name.lastIndexOf('.')),
      run: async () => {
        if (name.value.trim() === e.name) return;
        const path = await invoke('file_rename', { root: root(), path: e.path, name: name.value });
        moved(root(), `renaming ${e.name}`, [[e.path, path]]);
        S.editor.moved(e.path, path);
        forget(e.path);
        S.showStatus(`Renamed to ${baseOf(path)}`);
        again();
        show(parentOf(e.path), path);
      },
    });
  }
  function remove(e) {
    const list = many(e), paths = list.map((x) => x.path), at = root();
    const it = list.length > 1 || e.is_dir;
    ask({
      title: `Delete ${called(list)}?`, ok: 'Delete',
      body: list.length > 1 ? [el('ul', { class: 'replace-list' }, list.slice(0, 8).map((x) => el('li', {}, shortOf(x.path))), list.length > 8 ? el('li', { class: 'hint' }, `and ${list.length - 8} more`) : null)] : [],
      text: `${list.length > 1 ? 'They go' : e.is_dir ? 'The folder and everything in it go' : 'It goes'} to the recycle bin, so you can get ${it ? 'them' : 'it'} back.${paths.some((p) => S.connections.uses(p)) ? ' A connection works with it and will stop working.' : ''}`,
      run: async () => {
        // They leave the list at once; the list is read again when it is done.
        for (const p of paths) {
          const l = ex.listings.get(parentOf(p));
          if (l && l.entries) l.entries = l.entries.filter((x) => x.path !== p);
          found = found.filter((h) => h.path !== p);
          forget(p);
        }
        renderExplorer();
        drawFound();
        els.fileTree.querySelector('.tree-row')?.focus({ preventScroll: true });
        const gone = [];
        attempt(`Delete ${called(list)}`, async () => { for (const p of paths) { await toBin(at, [p]); gone.push(p); } S.showStatus(`${called(list)} ${list.length > 1 ? 'are' : 'is'} in the recycle bin`); })
          .then(() => { if (gone.length) S.did(`deleting ${called(gone)}`, () => fromBin(at, gone), () => toBin(at, gone)); });
      },
    });
  }
  const reveal = (path) => attempt('Show in the file manager', () => invoke('file_reveal', { path }));
  const copyPath = (path) => attempt('Copy the path', async () => { await navigator.clipboard.writeText(await invoke('path_text', { path })); S.showStatus('Path copied'); });

  /*── Convert ──*/
  const KIND = { stl: 'STL, for 3D printing', glb: 'GLB, a 3D model with materials', step: 'STEP, for CAD apps', ifc: 'IFC, for buildings (BIM)', dxf: 'DXF, a drawing', svg: 'SVG, a drawing', png: 'PNG, a picture', pdf: 'PDF', gbr: 'Gerber, a board outline', gcode: 'G-code, for a printer', wav: 'WAV, sound', html: 'HTML, a page' };
  const makes = (r) => r.makes && !/^Check/.test(r.verb);
  async function convert(e) {
    const list = e ? many(e).filter((x) => !x.is_dir) : [];
    if (!list.length) return S.showStatus('Pick a file in the Explorer first.', true);
    const infos = await attempt(`Convert ${called(list)}`, () => Promise.all(list.map((x) => invoke('file_info', { path: x.path }))));
    if (!infos) return;
    // For several files: what all of them can become.
    const all = infos[0].runs.filter(makes).filter((r) => infos.every((i) => i.runs.some((x) => x.id === r.id)));
    if (!all.length) {
      const text = list.length > 1
        ? 'These files have no conversion in common. Pick files of one type.'
        : 'Taricha has no conversion for this type of file. It converts STL, OBJ, PLY, FBX, GLB, STEP, IGES, SVG, DXF, OpenSCAD and KiCad files, among others.';
      return ask({ title: `Convert ${called(list)}`, text, ok: 'OK', run: async () => {} });
    }
    // Taricha's own come first: they are done at once.
    const ready = all.filter((r) => r.program).sort((a, b) => (b.tool === 'studio') - (a.tool === 'studio')), needs = all.filter((r) => !r.program);
    const choices = ready.map((r, i) => {
      const radio = el('input', { type: 'radio', name: 'convertTo', value: String(r.id) });
      radio.checked = i === 0;
      return el('label', { class: 'conn-check' }, radio, `${KIND[r.makes] || r.makes.toUpperCase()} (with ${toolName(r.tool)})`);
    });
    const more = needs.length ? el('p', { class: 'hint' }, `Also possible once it's installed: ${needs.map((r) => `${r.makes.toUpperCase()} with ${toolName(r.tool)}`).join(', ')}.`) : null;
    ask({
      title: `Convert ${called(list)}`, ok: ready.length ? 'Convert' : 'OK', body: [el('div', { class: 'ask-list', role: 'radiogroup', 'aria-label': 'Convert to' }, choices), more],
      text: ready.length ? 'You get a new file beside it. The one you have stays as it is.' : 'The app that converts this file isn\'t on this computer.',
      run: async (dialog) => { const id = dialog.querySelector('input:checked')?.value; const r = ready.find((x) => String(x.id) === id); if (r) (async () => { for (const x of list) await S.runFile(r, x); })(); },
    });
  }

  /*── Pack ──*/
  let packing = false;
  async function pack() {
    if (!root()) return openFirst();
    if (packing) return;
    packing = true;
    const at = root();
    S.showStatus('Packing the project…');
    const z = await attempt('Pack as ZIP', () => invoke('project_zip', { root: at }));
    packing = false;
    if (!z) return;
    const kept = z.left_out.length ? ` Left out, since they can hold passwords: ${[...new Set(z.left_out)].join(', ')}.` : '';
    S.showStatus(`${baseOf(z.path)} is ready: ${z.files} files, ${formatSize(z.size)}.${kept}`);
    if (ex.root === at) show(at, z.path);
  }

  /*── Search ──*/
  let found = [], turn = 0, timer = 0, note = '';
  function drawFound() {
    const on = Boolean(input.value.trim());
    results.hidden = !on;
    els.fileTree.hidden = on;
    if (!on) return;
    redraw(results, [el('li', { class: 'tree-note', role: 'status' }, note), ...found.map((h) => el('li', {}, el('button', {
      type: 'button', class: `${rowClass(h)} found-row`, 'data-key': h.path, title: h.path, 'aria-current': ex.selected?.path === h.path ? 'true' : null,
      ondblclick: () => edit(h), onclick: (ev) => {
        if (mark(ev, h)) return;
        if (h.is_dir) { input.value = ''; again(); show(h.path, null); return; }
        ex.selected = h;
        drawFound();
        document.dispatchEvent(new CustomEvent('studio:file', { detail: h }));
      },
    }, svgIcon(h.is_dir ? ICON_FOLDER : ICON_FILE, 'tree-icon'), el('span', { class: 'found-text' }, el('span', { class: 'tree-name' }, h.name),
      el('span', { class: 'found-where' }, h.line ? `Line ${h.line}: ${h.text}` : shortOf(parentOf(h.path)))))))]);
  }
  async function look() {
    const mine = ++turn, text = input.value.trim();
    found = [];
    if (!text || !root()) { note = 'Open a folder first.'; invoke('file_search_stop').catch(() => {}); drawFound(); return; }
    note = 'Looking…';
    drawFound();
    try {
      const id = await invoke('file_search', { root: root(), text });
      for (let done = false; !done;) {
        const got = await invoke('file_search_more', { turn: id, from: found.length });
        if (mine !== turn) return;
        done = got.done;
        found.push(...got.hits);
        const n = `${found.length}${got.cut ? ' or more' : ''} found`;
        note = !done ? (found.length ? `${n}, still looking…` : `Looking… ${got.looked} files so far`) : found.length ? n : 'Nothing found. Try another word.';
        if (got.hits.length || done || !found.length) drawFound();
      }
    } catch (e) { if (mine === turn) { note = errText(e); drawFound(); } }
  }
  const again = () => { clearTimeout(timer); timer = setTimeout(look, input.value.trim() ? 120 : 0); if (!input.value.trim()) drawFound(); };
  input.addEventListener('input', again);
  input.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && input.value) { e.preventDefault(); input.value = ''; again(); }
    if (e.key === 'ArrowDown') { e.preventDefault(); results.querySelector('.tree-row')?.focus(); }
  });
  document.addEventListener('studio:folder', () => { if (input.value) { input.value = ''; again(); } });
  function search() {
    if (!root()) return openFirst();
    S.setSideView('explorer');
    input.focus();
    input.select();
  }

  /*── The menu of a file or folder ──*/
  const items = (e) => [
    { label: 'New file…', run: () => newFile(e) },
    { label: 'New folder…', run: () => newFolder(e) },
    { label: 'Add files…', run: () => addFiles(e) },
    e && 'sep',
    e && !e.is_dir && S.editor.fits(e.name) && { label: 'Edit here', run: () => edit(e) },
    e && !e.is_dir && { label: 'Convert to…', run: () => convert(e) },
    e && { label: 'Cut', run: () => take(true) },
    e && { label: 'Copy', run: () => take(false) },
    clip && { label: 'Paste', run: paste },
    e && { label: 'Rename…', note: 'F2', run: () => rename(e) },
    e && { label: 'Duplicate', run: () => duplicate(e) },
    e && { label: 'Delete…', note: 'Del', danger: true, run: () => remove(e) },
    'sep',
    { label: 'Show in file manager', run: () => reveal(e ? e.path : root()) },
    { label: 'Copy path', run: () => copyPath(e ? e.path : root()) },
  ];
  for (const box of [els.fileTree, results]) {
    box.addEventListener('contextmenu', (ev) => {
      if (!root()) return;
      ev.preventDefault();
      const row = ev.target.closest('.tree-row');
      const r = (row || box).getBoundingClientRect(), e = row && entryOf(row.dataset.key);
      if (e && !marked.has(e.path)) mark({}, e);
      // From the keyboard there is no place of the mouse.
      const [x, y] = ev.button === 2 || ev.clientX ? [ev.clientX, ev.clientY] : [r.left + 24, r.bottom];
      popup(marked.size > 1 && row ? `${marked.size} files` : row ? baseOf(row.dataset.key) : baseOf(root()), x, y, items(e), row);
    });
    box.addEventListener('keydown', (ev) => {
      const row = ev.target.closest('.tree-row');
      const e = row && root() && entryOf(row.dataset.key);
      if (!e || ev.ctrlKey || ev.altKey) return;
      if (ev.key === 'F2') { ev.preventDefault(); rename(e); }
      if (ev.key === 'Delete') { ev.preventDefault(); remove(e); }
    });
  }
  $('explorerNew').addEventListener('click', (ev) => {
    const r = ev.currentTarget.getBoundingClientRect();
    popup('New', r.left, r.bottom + 4, [
      ...(root() ? items(null).slice(0, 3) : []), { label: 'New project…', run: newProject },
    ], ev.currentTarget, true);
  });
  $('folderChoose').addEventListener('click', openFolder);

  /*── Files dropped on the Explorer ──*/
  const over = (p) => {
    const at = p && document.elementFromPoint(p.x / devicePixelRatio, p.y / devicePixelRatio);
    if (!at || !root() || !at.closest('#viewExplorer')) return null;
    const row = at.closest('.tree-row');
    return folderFor(row && entryOf(row.dataset.key));
  };
  const drop = (on) => $('viewExplorer').classList.toggle('is-drop', on);
  tauriEvent('tauri://drag-over', (e) => drop(Boolean(over(e.payload.position))));
  tauriEvent('tauri://drag-leave', () => drop(false));
  tauriEvent('tauri://drag-drop', (e) => {
    drop(false);
    const folder = over(e.payload.position);
    if (folder && e.payload.paths && e.payload.paths.length) addThese(folder, e.payload.paths);
    const p = e.payload.position, at = p && document.elementFromPoint(p.x / devicePixelRatio, p.y / devicePixelRatio);
    if (at && at.closest('#aiForm')) S.showStatus('To give the AI a file, use the + button here or paste it');
  });

  /*── For the File menu ──*/
  const edit = (e) => { if (!e.is_dir) S.editor.open(e.path); };
  function selectAll() { if (!root()) return; marked.clear(); for (const r of rowsNow()) marked.add(r.dataset.key); drawMarks(); S.showStatus(`${marked.size} picked`); }
  S.ask = ask;
  /** An older version of a file as a file of its own beside it, opened in its app. */
  S.openOlder = (at, path, id) => attempt('Open the older version', async () => {
    const copy = await invoke('version_copy', { root: at, path, id });
    made(at, `opening an older version of ${baseOf(path)}`, [copy]);
    await reread(at, [parentOf(copy)]);
    try {
      const app = await invoke('open_file', { path: copy });
      S.showStatus(`Opening ${baseOf(copy)} in ${app}. Your own file stays as it is`);
    } catch { S.showStatus(`Saved it as ${baseOf(copy)}, beside your file`); }
  });
  S.files = {
    openFolder, search, mark, edit, paste, selectAll,
    cut: () => take(true), copy: () => take(false), canPaste: () => Boolean(clip && root()),
    menu() {
      const e = chosen(), none = !root(), noFile = !e;
      const recent = (prefs.recent || []).filter((p) => p !== ex.root).slice(0, 5);
      const on = e ? ` ${e.name.length > 24 ? `${e.name.slice(0, 22)}…` : e.name}` : '';
      return [
        { label: 'New file…', id: 'new-file', disabled: none, run: () => newFile(e) },
        { label: 'New from a template…', disabled: none, run: () => newFile(e, '=') },
        { label: 'New folder…', disabled: none, run: () => newFolder(e) },
        { label: 'New project…', run: newProject },
        'sep',
        { label: 'Open folder…', id: 'open-folder', run: openFolder },
        ...(recent.length ? [{ heading: 'Recent folders' }, ...recent.map((p) => ({ label: baseOf(p) || p, note: p.length > 34 ? `…${p.slice(-32)}` : p, run: () => { S.openFolder(p); S.setSideView('explorer'); } }))] : []),
        'sep',
        { label: 'Add files…', disabled: none, run: () => addFiles(e) },
        { label: 'Search in files…', id: 'search-files', disabled: none, run: search },
        { label: 'Pack as a ZIP', disabled: none, run: pack },
        'sep',
        { heading: e ? `Chosen file:${on}` : 'Pick a file in the Explorer for these' },
        { label: 'Convert to…', disabled: noFile, run: () => convert(e) },
        { label: 'Rename…', note: 'F2', disabled: noFile, run: () => rename(e) },
        { label: 'Duplicate', disabled: noFile, run: () => duplicate(e) },
        { label: 'Delete…', note: 'Del', disabled: noFile, run: () => remove(e) },
        { label: 'Show in file manager', disabled: none, run: () => reveal(e ? e.path : root()) },
        { label: 'Copy path', disabled: none, run: () => copyPath(e ? e.path : root()) },
        'sep',
        { label: 'Refresh folder', disabled: none, run: refreshFolder },
      ];
    },
    newFile: () => newFile((root() && anchor && entryOf(anchor)) || chosen()),
  };
})();
