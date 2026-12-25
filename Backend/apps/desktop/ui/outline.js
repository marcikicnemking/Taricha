// Taricha — two folds at the foot of the Explorer, as in VS
// Code: Outline (what is in the chosen file, a click goes there) and Timeline
// (the versions of it: what Taricha kept before each save, and commits).

(function () {
  const S = window.studio;
  let path = null, root = null, turn = 0;

  /*── Folds ──*/
  const folds = { files: true, outline: true, timeline: false, ...(prefs.folds || {}) };
  function fold(id) {
    const button = $(`${id}Fold`), box = button.closest('.fold');
    const draw = () => { button.setAttribute('aria-expanded', String(folds[id])); box.classList.toggle('is-open', folds[id]); };
    button.addEventListener('click', () => { folds[id] = !folds[id]; savePrefs({ folds }); draw(); if (folds[id] && id !== 'files') load(); });
    draw();
  }
  for (const id of ['files', 'outline', 'timeline']) fold(id);

  /*── What is in a file ──*/
  // Rows: [what it is, name, line, depth].
  const LINES = [
    [/\.(py|pyw)$/i, [[/^([ \t]*)(?:async\s+)?(def|class)\s+(\w+)/, (m) => [m[2] === 'class' ? 'class' : 'function', m[3], Math.floor(m[1].replace(/\t/g, '    ').length / 4)]], [/control\(\s*["']([^"']+)/, (m) => ['slider', m[1], 0]]]],
    [/\.(js|mjs|ts|tsx|jsx)$/i, [[/^(\s*)(?:export\s+)?(?:default\s+)?(?:async\s+)?(function\*?|class|interface|enum)\s+(\w+)/, (m) => [m[2].startsWith('f') ? 'function' : m[2], m[3], m[1].length > 1 ? 1 : 0]], [/^(\s*)(?:export\s+)?const\s+(\w+)\s*=\s*(?:async\s*)?(?:\([^)]*\)|\w+)\s*=>/, (m) => ['function', m[2], m[1].length > 1 ? 1 : 0]]]],
    [/\.rs$/i, [[/^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(fn|struct|enum|trait|mod|impl)\s+([^({;]+)/, (m) => [m[2], m[3].trim(), m[1].length ? 1 : 0]]]],
    [/\.(c|cpp|cc|h|hpp|cs|java|ino)$/i, [[/^(\s*)(?:public\s+|static\s+)*(class|struct|enum|namespace)\s+(\w+)/, (m) => [m[2], m[3], m[1].length ? 1 : 0]], [/^(\s*)[\w:<>*&\s]+\s[*&]?([\w:~]+)\([^;]*\)\s*(?:const\s*)?\{?\s*$/, (m) => (/^(if|for|while|switch|return|else)$/.test(m[2]) ? null : ['function', m[2], m[1].length ? 1 : 0])]]],
    [/\.scad$/i, [[/^\s*(module|function)\s+(\w+)/, (m) => [m[1], m[2], 0]], [/^(\w+)\s*=/, (m) => ['size', m[1], 0]]]],
    [/\.(m|sci|sce)$/i, [[/^\s*function\s+(?:[^=]*=\s*)?(\w+)/, (m) => ['function', m[1], 0]], [/^\s*(?:%%|\/\/\/)\s*(.+)/, (m) => ['part', m[1], 0]]]],
    [/\.mo$/i, [[/^(\s*)(?:partial\s+)?(model|package|function|block|connector|record|class)\s+(\w+)/, (m) => [m[2], m[3], m[1].length ? 1 : 0]], [/^\s*parameter\s+\S+\s+(\w+)/, (m) => ['parameter', m[1], 1]]]],
    [/\.(tcl|tk)$/i, [[/^\s*(proc|element|uniaxialMaterial|pattern)\s+(\S+(?:\s+\d+)?)/, (m) => [m[1], m[2], 0]]]],
    [/\.(cir|sp|spice|net)$/i, [[/^\.(subckt|model|tran|ac|dc|param|op)\b\s*(.*)/i, (m) => [m[1].toLowerCase(), m[2] || m[1], 0]], [/^([RCLVIQMDXBEFGHJK]\w+)\s/i, (m) => ['part', m[1], 0]]]],
    [/\.inp$/i, [[/^\*([A-Z][^,]*)(?:,\s*(.*))?/i, (m) => ['card', m[2] ? `${m[1]}, ${m[2]}` : m[1], /^(step|node|element|material)/i.test(m[1]) ? 0 : 1]]]],
    [/\.(lmp|lammps|in)$/i, [[/^(units|region|create_box|pair_style|fix|compute|dump|run|minimize)\s+(.+)/, (m) => [m[1], m[2], 0]]]],
    [/\.(md|markdown)$/i, [[/^(#{1,6})\s+(.+)/, (m) => ['heading', m[2], m[1].length - 1]]]],
    [/\.(toml|ini|cfg|tscn|tres|godot)$/i, [[/^\s*\[+([^\]]+)\]+/, (m) => ['part', m[1], 0]]]],
    [/\.(ya?ml)$/i, [[/^([\w-]+):/, (m) => ['key', m[1], 0]]]],
    [/\.css$/i, [[/^([^\s@{}][^{}]*)\{/, (m) => ['rule', m[1].trim(), 0]]]],
    [/\.(html?|svg|xml|sla|mlt|kdenlive|drawio)$/i, [[/<(\w[\w:-]*)[^>]*?\s(?:id|name)="([^"]+)"/, (m) => [m[1], m[2], 0]]]],
    [/\.obj$/i, [[/^(o|g|usemtl)\s+(.+)/, (m) => [m[1] === 'usemtl' ? 'material' : m[1] === 'o' ? 'part' : 'group', m[2], m[1] === 'o' ? 0 : 1]]]],
    [/\.stl$/i, [[/^\s*solid\s+(.+)/, (m) => ['part', m[1], 0]]]],
    [/\.(gcode|nc|ngc)$/i, [[/^;\s*(LAYER_CHANGE|LAYER:.*|TYPE:.*)/, (m) => ['step', m[1], m[1].startsWith('TYPE') ? 1 : 0]], [/^(T\d+|M6)\b/, (m) => ['tool', m[1], 0]]]],
    [/\.(step|stp)$/i, [[/=\s*(PRODUCT|MANIFOLD_SOLID_BREP|ADVANCED_BREP_SHAPE_REPRESENTATION)\s*\(\s*'([^']+)'/, (m) => [m[1] === 'PRODUCT' ? 'part' : 'shape', m[2], m[1] === 'PRODUCT' ? 0 : 1]]]],
    [/\.ifc$/i, [[/=\s*IFC(PROJECT|SITE|BUILDING|BUILDINGSTOREY|SPACE|WALL\w*|SLAB|DOOR|WINDOW|COLUMN|BEAM|ROOF|STAIR|BUILDINGELEMENTPROXY)\s*\(\s*'[^']*'\s*,\s*[^,]*,\s*'([^']*)'/, (m) => [m[1].toLowerCase(), m[2] || m[1].toLowerCase(), /^(PROJECT|SITE|BUILDING|BUILDINGSTOREY)$/.test(m[1]) ? 0 : 1]]]],
    [/\.(kicad_pcb|kicad_sch)$/i, [[/^\s*\((footprint|net|symbol|sheet)\s+(?:\d+\s+)?\(?(?:lib_id\s+)?"([^"]+)"/, (m) => [m[1], m[2], 0]]]],
    [/\.(csv|tsv)$/i, null],
    [/\.dxf$/i, null],
    [/\.json$/i, null],
    [/\.ipynb$/i, null],
  ];
  const MOST = 400;
  function outlineOf(name, text) {
    const kind = LINES.find(([re]) => re.test(name));
    if (!kind) return null;
    const rows = [], all = text.split('\n');
    if (/\.(csv|tsv)$/i.test(name)) return all[0].split(/[,;\t]/).map((c) => ['column', c.trim().replace(/^"|"$/g, ''), 1, 0]);
    if (/\.json$/i.test(name)) return all.flatMap((l, i) => { const m = l.match(/^( {1,4}|\t{1,2})"([^"]+)"\s*:/); return m ? [['key', m[2], i + 1, m[1].length > 2 || m[1] === '\t\t' ? 1 : 0]] : []; }).slice(0, MOST);
    if (/\.ipynb$/i.test(name)) return all.flatMap((l, i) => { const m = l.match(/^\s*"(#{1,6})\s+(.+?)(?:\\n)?",?\s*$/); return m ? [['heading', m[2], i + 1, m[1].length - 1]] : []; });
    if (/\.dxf$/i.test(name)) {
      // Pairs of lines: 0 LAYER, and 2 with its name.
      let layer = false;
      for (let i = 0; i + 1 < all.length; i += 2) {
        const [code, value] = [all[i].trim(), all[i + 1].trim()];
        if (code === '0') layer = value === 'LAYER' || value === 'BLOCK' ? value.toLowerCase() : false;
        else if (code === '2' && layer) { rows.push([layer, value, i + 2, 0]); layer = false; }
      }
      return rows.slice(0, MOST);
    }
    for (let i = 0; i < all.length && rows.length < MOST; i += 1) {
      if (all[i].length > 2000) continue;
      for (const [re, make] of kind[1]) {
        const m = all[i].match(re), row = m && make(m);
        if (row) { rows.push([row[0], row[1], i + 1, row[2]]); break; }
      }
    }
    return rows;
  }
  S.outlineOf = outlineOf;

  const note = (text) => el('li', { class: 'tree-note' }, text);
  function drawOutline(rows, why = '') {
    redraw($('outlineList'), why ? [note(why)] : !rows.length ? [note('Nothing to list in this file')] : rows.map(([kind, name, line, depth]) => el('li', {}, el('button', {
      type: 'button', class: 'tree-row outline-row', style: `--depth:${depth}`, 'data-key': `${line} ${name}`, title: `Line ${line}`, onclick: () => S.editor.open(path, line),
    }, el('span', { class: 'outline-kind' }, kind), el('span', { class: 'tree-name' }, name)))));
  }

  /*── Load what is unfolded, for the file that is chosen or edited ──*/
  async function load() {
    const mine = ++turn, at = path;
    if (!at) { drawOutline([], 'Choose a file'); $('timelineList').replaceChildren(note('Choose a file')); return; }
    if (folds.outline) {
      const name = baseOf(at), edited = S.editor.text(at);
      if (!LINES.some(([re]) => re.test(name))) drawOutline([], 'No outline for this kind of file');
      else if (edited != null) drawOutline(outlineOf(name, edited));
      else invoke('text_open', { root, path: at }).then((t) => { if (mine === turn) drawOutline(outlineOf(name, t.text)); }, (e) => { if (mine === turn) drawOutline([], errText(e)); });
    }
    if (folds.timeline) {
      invoke('file_timeline', { root, path: at }).then((all) => { if (mine === turn) drawTimeline(all || []); }, (e) => { if (mine === turn) $('timelineList').replaceChildren(note(errText(e))); });
    }
  }
  function choose(p) { if (p === path) return; path = p; root = state.explorer.root; load(); }
  document.addEventListener('studio:file', (e) => choose(e.detail && !e.detail.is_dir ? e.detail.path : null));
  document.addEventListener('studio:edit', (e) => { if (e.detail.startsWith(state.explorer.root || '\0')) choose(e.detail); });
  document.addEventListener('studio:folder', () => choose(null));
  document.addEventListener('studio:saved', () => { if (path) load(); });
  let timer = 0;
  document.addEventListener('studio:typed', (e) => { if (e.detail === path && folds.outline) { clearTimeout(timer); timer = setTimeout(() => { const t = S.editor.text(path); if (t != null) drawOutline(outlineOf(baseOf(path), t) || []); }, 250); } });

  /*── Timeline ──*/
  function ago(at) {
    const min = Math.round((Date.now() - at) / 60000), d = new Date(at);
    if (min < 1) return 'just now';
    if (min < 60) return `${min} min ago`;
    const time = d.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    return d.toDateString() === new Date().toDateString() ? `today ${time}` : `${d.toLocaleDateString()} ${time}`;
  }
  const label = (v) => (v.id.startsWith('git:') ? v.what : v.what === 'Saved' ? 'Before a save' : v.what);
  function drawTimeline(all) {
    redraw($('timelineList'), !all.length ? [note('No versions yet. Saving the file here, or a commit, adds one.')] : all.map((v) => el('li', {}, el('button', {
      type: 'button', class: 'tree-row time-row', 'data-key': v.id, title: `${label(v)}\n${new Date(v.at).toLocaleString()}${v.by ? `\nCommit by ${v.by}` : ''}`, onclick: () => compare(v),
    }, el('span', { class: 'tree-name' }, label(v)), el('span', { class: 'tree-size' }, ago(v.at))))));
  }
  async function compare(v) {
    const at = path, from = root;
    const older = el('button', { type: 'button', class: 'button', title: 'Saves it as a file of its own beside yours and opens that', onclick: () => S.openOlder(from, at, v.id) }, 'Open the older version');
    const back = el('button', { type: 'button', class: 'button', onclick: () => putBack(at, from, v) }, 'Put this version back');
    const show = (d) => S.showDiff({ title: baseOf(at), path: `${label(v)}, ${ago(v.at)}, and the file now`, actions: S.looksInside(at) ? [older, back] : [back], ...d });
    try {
      if (S.looksInside(at)) { show({ comparison: await invoke('version_compare', { root: from, path: at, id: v.id }) }); return; }
      const [old, now] = await Promise.all([invoke('version_text', { root: from, path: at, id: v.id }), invoke('text_open', { root: from, path: at }).catch(() => null)]);
      if (old == null || !now) show({ actions: [older, back], comparison: await invoke('version_compare', { root: from, path: at, id: v.id }) });
      else show({ diff: S.lineDiff(old, now.text) });
    } catch (e) { show({ note: errText(e) }); }
  }
  async function putBack(at, from, v) {
    try {
      let id = v.id;
      const go = async () => { id = await invoke('version_restore', { root: from, path: at, id }); S.editor.check(); document.dispatchEvent(new CustomEvent('studio:saved', { detail: at })); };
      await go();
      $('diffClose').click();
      S.showStatus(`${baseOf(at)} is back as it was. Ctrl+Z takes that back`);
      S.did(`putting back a version of ${baseOf(at)}`, go, go);
    } catch (e) { reportError('Put the version back', e); }
  }

  /*── Two texts, line by line, in the form git uses ──*/
  S.lineDiff = (a, b) => {
    const A = a.split('\n'), B = b.split('\n');
    let s = 0, e = 0;
    while (s < A.length && s < B.length && A[s] === B[s]) s += 1;
    while (e < A.length - s && e < B.length - s && A[A.length - 1 - e] === B[B.length - 1 - e]) e += 1;
    const x = A.slice(s, A.length - e), y = B.slice(s, B.length - e), out = [];
    // Longest common lines. Too many to compare: all of the middle is shown as changed.
    if (x.length * y.length <= 9e6 && x.length && y.length) {
      const w = y.length + 1, t = new Uint32Array((x.length + 1) * w);
      for (let i = x.length - 1; i >= 0; i -= 1) for (let j = y.length - 1; j >= 0; j -= 1) t[i * w + j] = x[i] === y[j] ? t[(i + 1) * w + j + 1] + 1 : Math.max(t[(i + 1) * w + j], t[i * w + j + 1]);
      let i = 0, j = 0;
      while (i < x.length || j < y.length) {
        if (i < x.length && j < y.length && x[i] === y[j]) { out.push(` ${x[i]}`); i += 1; j += 1; }
        else if (j >= y.length || (i < x.length && t[(i + 1) * w + j] >= t[i * w + j + 1])) { out.push(`-${x[i]}`); i += 1; }
        else { out.push(`+${y[j]}`); j += 1; }
      }
    } else out.push(...x.map((l) => `-${l}`), ...y.map((l) => `+${l}`));
    if (!out.length) return '';
    const before = A.slice(Math.max(0, s - 3), s), after = A.slice(A.length - e, A.length - e + 3);
    const rows = [...before.map((l) => ` ${l}`), ...out, ...after.map((l) => ` ${l}`)];
    // Long stretches without a change are left out.
    const near = new Uint8Array(rows.length);
    rows.forEach((r, i) => { if (r[0] !== ' ') for (let k = Math.max(0, i - 3); k <= Math.min(rows.length - 1, i + 3); k += 1) near[k] = 1; });
    let o = s - before.length + 1, n = o, text = '', gap = true;
    rows.forEach((r, i) => {
      if (near[i]) { if (gap) text += `@@ -${o} +${n} @@\n`; text += `${r}\n`; }
      gap = !near[i];
      if (r[0] !== '+') o += 1;
      if (r[0] !== '-') n += 1;
    });
    return text;
  };
  load();
})();
