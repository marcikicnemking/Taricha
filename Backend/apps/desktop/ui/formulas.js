// Taricha — the Formulas tab: a sheet of name = formula lines
// worked out by the core, sent to an open app, tested in another program or
// saved as a file for any app; materials, skill packs and the size of the
// selected part. A skill pack is off until the user picks it, and it changes
// nothing about the bridges.
// Nothing goes to an app without a click: on Send here, or on a line in the
// Connections tab that uses the formulas. After that the app and the sheet
// follow each other until Stop, several apps at once too; from a line it can
// also go one way, so that nothing comes back from the app. A line can open
// this tab for itself (line mode), and then the user gets back to it.
// Uses helpers from state.js.

(function () {
  const S = window.studio;
  const f = Object.fromEntries(['Sheet', 'Rows', 'App', 'Send', 'Test', 'File', 'Take', 'Time', 'TimeRow', 'Says', 'Hint', 'Material', 'Facts', 'Give', 'Copy', 'Measure', 'Example', 'Try', 'Next', 'NextTitle', 'NextFor', 'NextName', 'NextSteps', 'NextCode', 'NextText', 'NextCopy', 'Line', 'LineName', 'LineWay', 'LineUse', 'LineBack', 'LineWhy'].map((n) => [n, $(`formula${n}`)]));
  const EXAMPLE = `# One formula a line. Change a number and the rest follows.
arm_length = 500 mm
angle = 60 deg
reach = arm_length * cos(angle) in mm
thickness = 20 mm
weight = arm_length * thickness^2 * steel.density in kg
load = weight * g0 in N
swing = angle * sin(t * 2)   # t is the time in seconds
`;
  // What Try an example puts in the sheet, for the box the app makes.
  const BOX = `box_length = 400 mm
box_width = box_length / 2 in mm
box_height = 150 mm
`;
  // How to use a saved file in its app: the step, and what to paste there.
  const PYTHON = ['Put this at the top of your script. After it you can use every name in the sheet.', (p) => `exec(open("${p}").read())`];
  const USE_FILE = {
    m: ['Open the file and copy its lines into your script, above the place where you need them.'],
    sce: ['Put this at the top of your script. After it you can use every name in the sheet.', (p) => `exec("${p}", -1);`],
    scad: ['Put this at the top of your model. After it you can use every name in the sheet.', (p) => `include <${p}>`],
    mos: ['Run this first. After it you can use every name in the sheet.', (p) => `runScript("${p}");`],
    tcl: ['Put this at the top of your model. After it, write $ before a name to use it.', (p) => `source {${p}}`],
    lmp: ['Put this at the top of your input file. After it, write v_ before a name to use it.', (p) => `include "${p}"`],
    gd: ['In Project Settings, Globals, Autoload, add the file with the name Formulas. In a script, write Formulas. before a name to use it.'],
    rs: ['Put this in main.rs. After it, use a formula as formulas::name(t).', (p) => `#[path = "${p}"] mod formulas;`],
    lsp: ['Paste this in the command line. After it, type ! and a name where AutoCAD asks for a number.', (p) => `(load "${p}")`],
    ngspice: ['Put this in your netlist. After it, write a name in {} to use it.', (p) => `.include "${p}"`],
    openfoam: ['Put this at the top of the dictionary. After it, write $ before a name to use it.', (p) => `#include "${p}"`],
    solidworks: ['Open Tools, Equations, click Import and pick the file. After it, type = and a name in quotes as a dimension.'],
    fusion360: ['Open Modify, Change Parameters, and import the file. After it, type a name as a dimension.'],
  };
  // The units of a saved file, for apps that may work in others: nothing there says a number is in the wrong one.
  const SI = 'Lengths in the file are in metres and angles in radians. Where the app wants millimetres, write name * 1000; where it wants degrees, name * 180 / pi.';
  const USE_UNITS = {
    py: SI.replace('pi.', 'math.pi.'), m: SI, sce: SI.replace('pi.', '%pi.'),
    scad: 'Lengths in the file are in metres and angles in radians, but OpenSCAD counts in millimetres and degrees. Write name * 1000 for a length and name * 180 / PI for an angle.',
    tcl: 'Lengths in the file are in metres and angles in radians. Use the same units in the rest of your model.',
    lmp: 'The numbers in the file are in SI units: metres, kilograms, seconds. They fit an input file that says units si.',
    lsp: 'Lengths in the file are in millimetres and angles in radians. AutoCAD asks for angles in degrees: type (* 180 (/ name pi)) there.',
  };
  const TAKES = /\.(py|m|sce|sci|scad|gd|txt)$/i;

  let uses = [];            // what each app can do with formulas
  let materials = [];
  let rows = [];
  let there = null;         // { app, rows: Map(name -> { there, same }) }
  const linked = new Map(); // open app that follows the sheet -> { unsent: the sheet changed after it was sent there last, oneWay: nothing comes back }
  const sending = new Map(); // the same for an app that gets the sheet for the first time, until it has it
  let line = null;          // line mode: what openFor got, and busy
  let busy = '';            // what is going on, for the buttons
  let saved = null;         // the last file saved here: { app, path as its app needs it }
  let packs = [];
  let picked = null;        // the file picked in the Explorer
  let ready = null, loaded = false;
  let typing = 0, ask = 0;
  let typedAt = 0;          // when the user last typed in the sheet
  let working = Promise.resolve(true); // the last time the sheet was worked out: true if that went well

  const useOf = (id) => uses.find((u) => u.id === id) || {};
  const app = () => f.App.value;
  const number = (v) => (v === 0 ? '0' : Math.abs(v) >= 1e6 || Math.abs(v) < 1e-3 ? v.toExponential(4) : String(Number(v.toPrecision(6))));
  const broken = () => rows.some((r) => r.error);
  const time = () => { const t = Number(f.Time.value.replace(',', '.')); return Number.isFinite(t) ? t : 0; };

  function says(text, bad = false) {
    f.Says.textContent = text;
    f.Says.classList.toggle('is-err', bad);
    if (bad && !f.Says.offsetParent) S.showStatus(text, true); // another tab is open
  }

  /*── The sheet ──*/
  function work(save = true) {
    if (save) { clearTimeout(typing); typing = 0; }
    return (working = workOut(save));
  }

  async function workOut(save) {
    const mine = ask += 1;
    const sheet = f.Sheet.value;
    let got;
    try { got = await invoke('formulas_work', { sheet, t: time(), save }); } catch (e) { says(errText(e), true); return false; }
    if (mine !== ask) return false;
    rows = got || [];
    render();
    if (rows.length && !broken()) await Promise.all([...[...linked].filter(([, to]) => to.unsent).map(([id]) => send(id, true)), writeFiles()]);
    return true;
  }

  const workSoon = () => { clearTimeout(typing); typing = setTimeout(work, 100); };

  // Waits until `rows` are about what is in the sheet now; false if they can't be.
  async function worked() {
    if (typing || !await working) work();
    for (;;) {
      const last = working, good = await last;
      if (typing) work(); else if (last === working) return good;
    }
  }

  const resend = (but) => { for (const [id, to] of linked) if (id !== but) to.unsent = true; };

  function changed() {
    ask += 1;               // an answer on its way is about the text before
    there = null;
    resend();
    workSoon();
  }

  // Put lines in the sheet. A name that is there already gets the new line
  // (`replace`: true, or the lines that may be replaced) or stays as it is.
  function addLines(text, replace) {
    const nameOf = (l) => (l.match(/^\s*(\w+)\s*=/) || [])[1];
    const lines = f.Sheet.value.replace(/\s+$/, '').split('\n').filter((l, i, all) => l || all.length > 1);
    let added = 0, kept = 0;
    for (const line of text.split('\n').filter((l) => l.trim())) {
      const at = nameOf(line) ? lines.findIndex((l) => nameOf(l) === nameOf(line)) : -1;
      if (at < 0) { lines.push(line); added += 1; } else if (lines[at] === line) continue; else if (replace === true || (replace && replace.includes(lines[at]))) { lines[at] = line; added += 1; } else kept += 1;
    }
    f.Sheet.value = `${lines.join('\n')}\n`;
    changed();
    return { added, kept };
  }

  /*── Drawing ──*/
  function render() {
    f.TimeRow.hidden = !rows.some((r) => r.moves);
    f.Example.hidden = Boolean(f.Sheet.value.trim());
    const head = there ? el('tr', {}, ['Name', 'Value', '', `In ${toolName(there.app)}`].map((t) => el('th', { scope: 'col' }, t))) : null;
    f.Rows.replaceChildren(...(rows.length ? [el('table', { class: 'formula-table' },
      head ? el('thead', {}, head) : null,
      el('tbody', {}, rows.map((r) => {
        if (r.error) return el('tr', { class: 'is-err' }, el('th', { scope: 'row' }, r.name || `Line ${r.line}`), el('td', { colspan: '3', class: 'formula-error' }, r.error));
        const other = there && there.rows.get(r.name);
        // Degrees Celsius don't start at zero kelvin.
        const slope = { degC: 1, degF: 1.8 }[r.unit] || (r.si ? r.value / r.si : 0);
        return el('tr', {}, el('th', { scope: 'row' }, r.name), el('td', { class: 'formula-value' }, number(r.value)), el('td', {}, r.unit),
          !there ? null : el('td', { class: other && other.same ? 'is-same' : 'is-other' },
            !other || other.there == null ? 'not there' : other.same ? 'the same' : slope ? `${number(r.value + (other.there - r.si) * slope)} ${r.unit}`.trim() : 'different'));
      })))] : [el('p', { class: 'hint' }, 'The results appear here while you type.')]));
    renderApp();
  }

  function renderApp() {
    const use = useOf(app());
    const name = toolName(app());
    const good = rows.length > 0 && !broken() && !busy;
    f.Send.hidden = !use.live;
    f.Send.textContent = linked.has(app()) ? `Stop following ${name}` : `Send to ${name}`;
    f.Send.disabled = linked.has(app()) ? false : !good;
    f.Test.hidden = !use.test;
    f.Test.textContent = busy === 'test' ? 'Testing…' : `Test in ${toolName(use.test)}`;
    f.Test.disabled = !good;
    f.File.textContent = `Save file for ${name}`;
    f.File.disabled = !good;
    const follow = (oneWay, then) => {
      const names = [...linked].filter(([, to]) => Boolean(to.oneWay) === oneWay).map(([id]) => toolName(id));
      return names.length ? `${names.join(' and ')} follow${names.length > 1 ? '' : 's'} the sheet${then(names.length > 1)}.` : null;
    };
    f.Hint.textContent = linked.size ? [follow(false, () => ', and a number you change there comes back here'), follow(true, (many) => ` and send${many ? '' : 's'} nothing back`)].filter(Boolean).join(' ')
      : use.live ? `${name} gets the formulas while it is open and works them out itself.`
        : { formulas: `${name} gets the formulas in its own language.`, results: `${name} gets the results, not the formulas, in the units it works in.`, table: `${name} has no formulas of this kind: it gets a table with names, values and units.` }[use.file] || '';
    f.Take.textContent = picked && TAKES.test(picked.name) ? `Take formulas from ${picked.name}` : 'Take formulas from a file';
    f.Try.disabled = Boolean(busy);
    f.Take.disabled = !(picked && TAKES.test(picked.name));
    f.Take.title = f.Take.disabled ? 'Pick a .py, .m, .sce, .sci, .scad, .gd or .txt file in the Explorer first' : picked.path;
    const partApp = ['blender', 'freecad'].filter((id) => state.tools.some((t) => t.id === id && t.connected && t.live));
    f.Measure.disabled = f.Give.disabled = !partApp.length || Boolean(busy);
    f.Measure.title = f.Give.title = partApp.length ? `The part selected in ${toolName(partIn(partApp))}` : 'Connect and open Blender or FreeCAD first, then select a part there';
    renderNext();
    renderLine();
  }

  // What to do in the app now, so that something there uses the formulas.
  function nextIn(id, name) {
    const me = linked.get(id);
    const there = (me && me.names.find(([n]) => n === name) || [])[1] || name;
    if (id === 'blender') return { steps: [`In the list of objects, click ${me.place}. In the Object tab (the orange square), open Custom Properties at the very bottom.`, `Right-click the number of ${there} and choose Copy as New Driver.`, 'Click your part, right-click one of its numbers, such as Location X, and choose Paste Driver. Lengths come in metres. Scale works too, but it multiplies the size the part has: a 2 m cube with Scale 0.5 is 1 m.'], short: `they are on the object ${me.place}` };
    // The sheet in FreeCAD holds angles as plain numbers in radians, and it takes a plain number for degrees.
    const code = me && `${me.place}.${there}${rows.some((r) => r.name === name && r.angle) ? ' * 1 rad' : ''}`;
    if (id === 'freecad') return { steps: ['Click your part, and on the Data tab below the list of parts click the number that should follow.', 'Click the small f(x) at the end of that number, put this in the window that opens, and click OK:'], code, short: `write ${code} where a number goes` };
    return { steps: ['Lengths come in metres and angles in radians. For a size in millimetres, such as a symbol, add * 1000 after the name; for an angle in degrees, write degrees( ) around it.', 'Open an expression, for example for a label or the size of a symbol, and paste this:'], code: `@${there}`, short: `write @${there} in an expression` };
  }

  function renderNext() {
    const id = app(), me = linked.get(id), file = !me && saved && saved.app === id ? saved : null;
    f.Next.hidden = !((me && me.names.length) || file);
    if (f.Next.hidden) return;
    f.NextTitle.textContent = `Next, in ${toolName(id)}`;
    f.NextFor.hidden = Boolean(file);
    let next;
    if (file) {
      const [step, code] = USE_FILE[id] || USE_FILE[file.path.split('.').pop()] || (file.path.endsWith('.py') ? PYTHON : ['Open the file, there or in a text editor, and copy the numbers you need.']);
      const units = USE_UNITS[file.path.split('.').pop()];
      next = { steps: units ? [units, step] : [step], code: code ? code(file.path) : '' };
    } else {
      const names = me.names.map(([n]) => n);
      if ([...f.NextName.options].map((o) => o.value).join() !== names.join()) {
        const was = f.NextName.value;
        f.NextName.replaceChildren(...names.map((n) => el('option', { value: n }, n)));
        if (names.includes(was)) f.NextName.value = was;
      }
      next = nextIn(id, f.NextName.value);
    }
    const key = next.steps.join('\n');
    if (f.NextSteps.dataset.key !== key) { // drawn often: a step the user marks stays marked
      f.NextSteps.dataset.key = key;
      f.NextSteps.classList.toggle('is-one', next.steps.length === 1);
      f.NextSteps.replaceChildren(...next.steps.map((s) => el('li', {}, s)));
    }
    f.NextCode.hidden = !next.code;
    if (f.NextText.textContent !== (next.code || '')) f.NextText.textContent = next.code || '';
  }

  function renderLine() {
    f.Line.hidden = !line;
    f.Send.classList.toggle('primary', !line);
    if (!line) return;
    const wrong = rows.find((r) => r.error);
    const why = line.used ? '' : !line.apps.length ? `${toolName(line.to)} takes formulas as a file: use Save file.`
      : wrong ? `Correct the mistake in line ${wrong.line} first.` : !rows.length ? 'Write a formula first.' : '';
    f.LineName.textContent = `Formulas for ${line.name}`;
    f.LineWay.textContent = line.way || '';
    f.LineUse.hidden = !line.used && !line.apps.length;
    f.LineUse.textContent = line.used ? 'Take off this line' : 'Use on this line';
    f.LineUse.disabled = Boolean(why || line.busy);
    if (f.LineWhy.textContent !== why) f.LineWhy.textContent = why; // it is read out when it is set
  }
  const partIn = (open = ['blender', 'freecad'].filter((id) => state.tools.some((t) => t.id === id && t.connected && t.live))) => (open.includes(app()) ? app() : open[0]);

  function renderMaterial() {
    const m = materials.find((x) => x.id === f.Material.value);
    if (!m) return;
    const fact = (label, v, unit) => (!v ? null : `${label} ${number(v)} ${unit}`);
    f.Facts.textContent = [fact('density', m.density, 'kg/m³'), fact('stiffness', m.stiffness / 1e9, 'GPa'), fact('strength', m.strength / 1e6, 'MPa'), fact('conductivity', m.conductivity, 'W/(m·K)'), fact('expansion', m.expansion * 1e6, 'µm/(m·K)'), fact('heat', m.heat, 'J/(kg·K)')].filter(Boolean).join(', ')
      + `. In a formula: ${m.id}.density`;
  }

  // The materials by group, for a list to choose from.
  const materialList = () => [...new Set(materials.map((m) => m.kind))].map((kind) => el('optgroup', { label: kind },
    materials.filter((m) => m.kind === kind).map((m) => el('option', { value: m.id }, m.name))));

  /*── Skill packs: settings, formulas and a note for the AI ──*/
  const pack = () => packs.find((p) => p.id === prefs.pack);
  const own = (all, id) => (all && Object.hasOwn(all, id) ? all[id] : null); // a pack may be called constructor
  const packValues = (p) => ({ ...Object.fromEntries(p.fields.map((x) => [x.name, x.default || ''])), ...own(prefs.packValues, p.id) });

  function renderPack() {
    const p = pack();
    $('packPick').value = p ? p.id : '';
    $('packAdd').hidden = $('packForm').hidden = !p;
    $('packAbout').textContent = p ? p.about : 'Off. A pack fills in the usual settings and formulas of a field and tells the AI about them.';
    if (!p) return;
    const values = packValues(p);
    $('packForm').replaceChildren(...p.fields.map((x) => {
      const input = x.type === 'material' ? el('select', {}, materialList()) : el('input', { type: 'text', autocomplete: 'off', spellcheck: 'false' });
      input.value = values[x.name];
      input.addEventListener('change', () => {
        const all = { ...(prefs.packValues || {}) };
        all[p.id] = { ...packValues(p), [x.name]: input.value.trim() || x.default || '' };
        input.value = all[p.id][x.name];
        savePrefs({ packValues: all });
      });
      return el('label', {}, x.label || x.name, el('span', {}, input, x.unit || null));
    }));
  }

  const addPack = () => doing('pack', async () => {
    const p = pack();
    const text = await invoke('pack_lines', { id: p.id, values: packValues(p) });
    // Lines this pack put there may change with its settings, the user's own don't.
    const got = addLines(text, own(prefs.packLines, p.id) || []);
    savePrefs({ packLines: { ...(prefs.packLines || {}), [p.id]: text.split('\n') } });
    says(`${p.name}: ${got.added ? `${got.added} line${got.added === 1 ? '' : 's'} put in the sheet` : 'the sheet has these lines already'}${got.kept ? `, ${got.kept} left as ${got.kept === 1 ? 'it was' : 'they were'}` : ''}`);
  });

  async function loadPacks() {
    if (!packs.length) packs = (await invoke('packs')) || [];
  }
  S.packName = () => (pack() ? pack().name : '');
  // What the AI is told while a pack is on.
  S.packNote = () => {
    const p = pack();
    if (!p) return '';
    const values = packValues(p);
    const unit = (x) => (x.unit && /^[-\d.,\s]+$/.test(values[x.name]) ? ` ${x.unit}` : '');
    return `The user turned on the skill pack "${p.name}". Settings: ${p.fields.map((x) => `${x.label || x.name} ${values[x.name]}${unit(x)}`).join('; ')}. ${p.guide}`.trim().slice(0, 4000);
  };

  /*── The buttons ──*/
  // One thing at a time; what goes wrong is said under the sheet.
  async function doing(what, run) {
    busy = what;
    renderApp();
    try { await run(); } catch (e) { says(errText(e), true); }
    busy = '';
    renderApp();
  }

  async function send(to, again = false, oneWay = false) {
    const sheet = f.Sheet.value, t = time();
    const list = again ? linked : sending;
    const me = again ? linked.get(to) : { oneWay, names: [], place: 'Formulas' };
    if (!again) sending.set(to, me);
    try {
      me.sent = invoke('formulas_send', { tool_id: to, sheet, t });
      const got = await me.sent;
      if (got) Object.assign(me, { names: got.names, place: got.place });
      if (list.get(to) !== me) return; // stopped meanwhile
      me.unsent = f.Sheet.value !== sheet || time() !== t;
      if (!again) {
        sending.delete(to);
        linked.set(to, me);
        says(`Sent to ${toolName(to)}`);
        follow(to, me);
        S.drawConnections();
      }
    } catch (e) { if (list.get(to) === me) letGo(to, errText(e)); }
    renderApp();
  }

  // The app doesn't follow the sheet any more.
  function letGo(to, why = '') {
    sending.delete(to);
    linked.delete(to);
    if (there && there.app === to) there = null;
    says(why, Boolean(why));
    render();
    S.drawConnections();
  }

  // What the app has now. A number changed there should be in the sheet and in
  // the other apps in under 300 ms; one that sends nothing back can wait.
  async function follow(to, me) {
    const mine = () => linked.get(to) === me; // one at a time, also after Stop and Send again
    while (mine()) {
      await new Promise((r) => setTimeout(r, me.oneWay ? 1000 : 120));
      if (!mine() || me.unsent) continue;
      const sheet = f.Sheet.value, t = time();
      let got;
      try { got = await invoke('formulas_read', { tool_id: to, sheet, t }); } catch (e) {
        if (mine()) letGo(to, errText(e));
        return;
      }
      if (!mine() || me.unsent || f.Sheet.value !== sheet || !got) continue;
      if (me.oneWay) { // only to see what it has
        // With a number changed there, the core compared with that one instead of the sheet's.
        if (got.text) for (const r of got.tested) {
          const row = rows.find((x) => x.name === r.name && !x.moves);
          if (row && r.there != null) r.same = Math.abs(r.there - row.si) <= Math.abs(row.si) * 1e-6;
        }
        got.text = null;
        got.t = t;
      }
      if (got.text) {
        f.Sheet.value = got.text;
        says(`Changed in ${toolName(to)}`);
      }
      const moved = document.activeElement !== f.Time && t !== got.t;
      if (moved) f.Time.value = number(got.t);
      const moves = moved && rows.some((r) => r.moves);
      if (got.text || moves) resend(to); // the other apps get it too
      const seen = JSON.stringify(got.tested);
      const news = to === (linked.has(app()) ? app() : [...linked.keys()][0]) && (seen !== me.seen || !there || there.app !== to);
      me.seen = seen;
      if (news) there = { app: to, rows: new Map(got.tested.map((r) => [r.name, r])) };
      if (got.text || moves) await work(Boolean(got.text)); else if (news) render();
    }
  }

  /*── Formulas made in an app itself, or in a script, for a line ──*/
  const sources = new Map();  // app or file:path -> { id, path, back: the sheet's numbers go back there, text, count, plain, kept, error }
  const files = new Map();    // app that takes formulas as a file only -> { sheet: as written last, path, error }
  const lineName = (l) => (l.match(/^\s*(\w+)\s*=/) || [])[1];
  const byName = (lines) => new Map(lines.map((l) => [lineName(l), l]));

  // What comes from there goes in the sheet: lines that changed there, and
  // never over one of the user's own. `all`: also those that were taken out here.
  function putOwn(key, text, all, again = []) {
    const last = byName(own(prefs.ownLines, key) || []), now = byName(text.split('\n').filter(Boolean));
    const lines = f.Sheet.value.replace(/\s+$/, '').split('\n').filter((l, i, every) => l || every.length > 1);
    const kept = [];
    for (const [name, l] of now) {
      const at = lines.findIndex((x) => lineName(x) === name), mine = last.has(name);
      if (at < 0) { if (all || last.get(name) !== l) lines.push(l); }
      else if (!mine && lines[at] !== l) { kept.push(name); now.delete(name); }
      else if (all || last.get(name) !== l || again.includes(name)) lines[at] = l;
    }
    for (const [name, l] of last) {
      const at = now.has(name) ? -1 : lines.indexOf(l);
      if (at >= 0) lines.splice(at, 1);
    }
    savePrefs({ ownLines: { ...(prefs.ownLines || {}), [key]: [...now.values()] } });
    const sheet = `${lines.join('\n')}\n`;
    if (sheet !== f.Sheet.value) {
      const at = f.Sheet.selectionStart;
      f.Sheet.value = sheet;
      if (document.activeElement === f.Sheet) f.Sheet.setSelectionRange(at, at);
      ask += 1;
      there = null;
      resend();
    }
    return kept;
  }

  // Both ways: a number changed here goes to its place in the app.
  async function giveOwn(key, me) {
    if (typing || !await working || (document.activeElement === f.Sheet && performance.now() - typedAt < 500)) return []; // half a number
    const here = byName(f.Sheet.value.split('\n'));
    const names = [...byName(own(prefs.ownLines, key) || [])].filter(([name, l]) => here.has(name) && here.get(name) !== l).map(([name]) => name);
    const good = names.filter((name) => rows.some((r) => r.name === name && r.input && !r.error));
    if (good.length) await invoke('formulas_give', { tool_id: me.id, sheet: f.Sheet.value, names: good });
    return good;
  }

  async function drawOwn(key, me) {
    const mine = () => sources.get(key) === me;
    if (!await load()) return;
    while (mine()) {
      const began = performance.now();
      let said = me.error;
      try {
        const given = me.back && me.text ? await giveOwn(key, me) : [];
        const got = me.path ? { text: await invoke('formulas_take', { path: me.path }), plain: 0 } : await invoke('formulas_own', { tool_id: me.id });
        if (!mine()) return;
        me.error = '';
        if (got.text !== me.text || given.length) {
          me.kept = putOwn(key, got.text, !me.text, given);
          Object.assign(me, { text: got.text, plain: got.plain, count: got.text.split('\n').filter(Boolean).length - me.kept.length });
          await work();
          said = null;
        }
      } catch (e) {
        if (!mine()) return;
        me.error = errText(e);
      }
      if (said !== me.error) S.drawConnections();
      // A big scene takes a while to read: most of the time stays the app's.
      await new Promise((r) => setTimeout(r, me.error ? 1000 : Math.max(120, 4 * (performance.now() - began))));
    }
  }

  async function writeFiles() {
    for (const [id, me] of files) {
      const sheet = f.Sheet.value;
      if (me.sheet === sheet) continue;
      me.sheet = sheet;
      try {
        me.path = await invoke('formulas_write', { tool_id: id, sheet, t: time(), folder: state.explorer.root || '' });
        me.error = '';
        if (state.explorer.listings.has(state.explorer.root)) loadListing(state.explorer.root);
      } catch (e) { me.error = errText(e); me.sheet = null; }
      S.drawConnections();
    }
  }

  // Shows the tab with this app chosen, for a line or just so.
  async function show(id, mine = null) {
    line = mine;
    S.setPanelTab('formulas');
    renderLine();
    if (!await load() || line !== mine) return;
    f.App.value = id;
    says('');
    renderApp();
    if (mine) f.Sheet.focus();
  }

  // Use on this line, or Take off this line; then back to the connections,
  // unless the user went somewhere else meanwhile.
  async function finishLine() {
    const mine = line;
    mine.busy = true;
    renderLine();
    let done = false;
    try {
      if (mine.used || (await worked() && rows.length && !broken())) {
        says('');
        await (mine.used ? mine.stop() : mine.use());
        done = true;
      }
    } catch (e) { says(errText(e), true); }
    mine.busy = false;
    renderLine();
    if (!done || line !== mine) return;
    S.setPanelTab('connections');
    if (f.Says.classList.contains('is-err')) S.showStatus(f.Says.textContent, true); // an app didn't take them
  }

  // The same from a line in the Connections tab.
  S.formulas = {
    // want: [{ key, id or path, back }], and the apps that get a file.
    own(want, toFiles) {
      for (const key of sources.keys()) if (!want.some((w) => w.key === key)) sources.delete(key);
      for (const w of want) {
        const me = sources.get(w.key);
        if (me) { me.back = w.back; continue; }
        const fresh = { ...w, text: '', count: 0, plain: 0, kept: [], error: '' };
        sources.set(w.key, fresh);
        drawOwn(w.key, fresh);
      }
      for (const id of files.keys()) if (!toFiles.includes(id)) files.delete(id);
      const more = toFiles.filter((id) => !files.has(id));
      for (const id of more) files.set(id, { sheet: null, path: '', error: '' });
      if (more.length && [...sources.values()].some((s) => s.text) && rows.length && !broken()) writeFiles();
    },
    source: (key) => sources.get(key),
    file: (id) => files.get(id),
    takes: (path) => TAKES.test(path),
    ready: () => rows.length > 0 && !broken(),
    mistake: () => rows.find((r) => r.error),
    load: () => load(),
    async sheet() { await load(); return f.Sheet.value; },
    // The whole sheet at once: what the AI changed, or that taken back.
    async put(text) { await load(); f.Sheet.value = text; changed(); },
    live: (id) => Boolean(useOf(id).live),
    on: (id) => linked.has(id),
    // In a few words, how to use one of them in an app that has them.
    use: (id) => (linked.has(id) && linked.get(id).names.length ? `In ${toolName(id)}, ${nextIn(id, linked.get(id).names[0][0]).short}.` : ''),
    both: (id) => linked.has(id) && !linked.get(id).oneWay,
    open: (id) => show(id),
    openFor: (what) => show(what.to, { ...what }),
    // Those in `only` get the formulas and send nothing back.
    async send(ids, only = []) {
      if (await load() && await worked() && rows.length && !broken()) {
        await Promise.allSettled(ids.map((id) => {
          const oneWay = only.includes(id), me = linked.get(id) || sending.get(id);
          if (!me) return send(id, false, oneWay);
          me.oneWay = oneWay;
          return me.sent;
        }));
        renderApp();
      }
      return ids.filter((id) => linked.has(id));
    },
    stop: (ids) => ids.forEach((id) => { if (linked.has(id) || sending.has(id)) letGo(id); }),
  };

  const test = () => doing('test', async () => {
    const to = useOf(app()).test, sheet = f.Sheet.value;
    const got = await invoke('formulas_test', { tool_id: to, sheet, t: time() });
    if (f.Sheet.value !== sheet) return;
    there = { app: to, rows: new Map(got.map((r) => [r.name, r])) };
    const bad = got.filter((r) => !r.same).length;
    says(bad ? `${bad} of ${got.length} came out different in ${toolName(to)}` : `${toolName(to)} gets the same results`, bad > 0);
    render();
  });

  const saveFile = () => doing('file', async () => {
    const folder = state.explorer.root;
    const path = await invoke('formulas_write', { tool_id: app(), sheet: f.Sheet.value, t: time(), folder: folder || '' });
    const there = await invoke('path_text', { path }).catch(() => path); // as Windows writes it, also from WSL
    saved = { app: app(), path: String(there || path).replace(/\\/g, '/') };
    says(`Saved ${path}`);
    if (state.explorer.listings.has(folder)) loadListing(folder);
  });

  // A box in Blender or FreeCAD that follows the sheet, to see how it works.
  const tryIt = () => doing('example', async () => {
    addLines(BOX, false);
    if (!await worked()) return;
    const wrong = rows.find((r) => r.error), to = partIn();
    if (wrong) { says(`Correct the mistake in line ${wrong.line} first, then click Try an example again`, true); return; }
    if (!to) { says('Three formulas for a box are in the sheet. To see the box, open Blender or FreeCAD from Bridges and click Try an example again'); return; }
    f.App.value = to;
    if (!linked.has(to)) await send(to);
    if (!linked.has(to)) return; // it says why
    await invoke('formulas_example', { tool_id: to });
    says(`There is a box in ${toolName(to)} now. Change the number of box_length in the sheet: the box follows, and its width stays half its length`);
    f.NextName.value = 'box_length';
    renderNext();
    // Ready to type another number.
    const at = f.Sheet.value.match(/^([ \t]*box_length[ \t]*=[ \t]*)([\d.,]+)/m);
    if (!at) return;
    f.Sheet.focus();
    f.Sheet.setSelectionRange(at.index + at[1].length, at.index + at[0].length);
    f.Sheet.scrollTop = (f.Sheet.value.slice(0, at.index).split('\n').length - 2) * parseFloat(getComputedStyle(f.Sheet).lineHeight);
    f.Says.scrollIntoView({ block: 'nearest' });
  });

  const take = () => doing('take', async () => {
    const got = addLines(await invoke('formulas_take', { path: picked.path }), false);
    says(`${got.added} added from ${picked.name}${got.kept ? `, ${got.kept} left out because the sheet has these names already` : ''}`);
  });

  const measure = () => doing('measure', async () => {
    const got = await invoke('part_measure', { tool_id: partIn() });
    addLines(got.text, true);
    const m = f.Material.value;
    says(got.open ? `${got.name} isn't a closed shape, so it has no volume` : `Measured ${got.name}. Its weight: part_weight = part_volume * ${m}.density in kg`);
  });

  const give = () => doing('give', async () => {
    const to = partIn(), m = f.Material.selectedOptions[0].textContent;
    const n = await invoke('part_material', { tool_id: to, id: f.Material.value });
    says(`${n} part${n === 1 ? '' : 's'} in ${toolName(to)} now look${n === 1 ? 's' : ''} like ${m}`);
  });

  const copy = () => doing('copy', async () => {
    await navigator.clipboard.writeText(await invoke('material_text', { id: f.Material.value }));
    says('Copied for a CalculiX model in mm, N and tonnes');
  });

  /*── Start ──*/
  async function open() {
    // The sheet, the results and the material need this much.
    if ($('logPanel').offsetHeight < 300) S.setPanelSize('log', 320);
    if (await load()) renderApp();
  }

  // Once, also when the Connections tab asks first.
  const load = () => (ready ||= fill().then(() => true, (e) => { ready = null; says(errText(e), true); return false; }));
  async function fill() {
    const [sheet, list, stuff] = await Promise.all([invoke('formulas_load'), invoke('formulas_uses'), invoke('materials'), loadPacks().catch(() => {})]);
    uses = list || [];
    materials = stuff || [];
    if (!f.Sheet.value) f.Sheet.value = sheet || '';
    const group = (label, test) => {
      const ids = uses.filter(test).sort((a, b) => toolName(a.id).localeCompare(toolName(b.id)));
      return ids.length ? el('optgroup', { label }, ids.map((u) => el('option', { value: u.id }, toolName(u.id)))) : null;
    };
    f.App.replaceChildren(...[
      group('While it is open', (u) => u.live),
      group('Formulas, and a test', (u) => !u.live && u.test),
      group('Formulas in a file', (u) => !u.live && !u.test && u.file === 'formulas'),
      group('Results in a file', (u) => u.file === 'results'),
      group('A table in a file', (u) => !u.live && u.file === 'table'),
    ].filter(Boolean));
    f.Material.replaceChildren(...materialList());
    f.Material.value = 'steel';
    $('packPick').replaceChildren(el('option', { value: '' }, 'None'), ...packs.map((p) => el('option', { value: p.id }, p.name)));
    renderPack();
    renderMaterial();
    render();
    loaded = true;
    if (f.Sheet.value.trim()) await work(false);
  }

  f.Sheet.addEventListener('input', () => { typedAt = performance.now(); changed(); });
  f.Time.addEventListener('input', () => { resend('blender'); workSoon(); });
  f.App.addEventListener('change', () => { says(''); renderApp(); });
  f.Material.addEventListener('change', renderMaterial);
  $('packPick').addEventListener('change', (e) => { savePrefs({ pack: e.target.value }); renderPack(); says(''); });
  $('packAdd').addEventListener('click', async () => { await addPack(); f.Says.scrollIntoView({ block: 'nearest' }); }); // a long form pushes it out of sight
  f.Send.addEventListener('click', () => {
    if (linked.has(app())) letGo(app()); else doing('send', () => S.formulas.send([app()])).then(() => f.Next.scrollIntoView({ block: 'nearest' }));
  });
  f.LineUse.addEventListener('click', finishLine);
  f.LineBack.addEventListener('click', () => S.setPanelTab('connections'));
  f.Test.addEventListener('click', test);
  f.File.addEventListener('click', () => saveFile().then(() => f.Next.scrollIntoView({ block: 'nearest' })));
  f.Take.addEventListener('click', take);
  f.Try.addEventListener('click', tryIt);
  f.NextName.addEventListener('change', renderNext);
  f.NextCopy.addEventListener('click', () => navigator.clipboard.writeText(f.NextText.textContent).then(() => says('Copied'), (e) => says(errText(e), true)));
  f.Measure.addEventListener('click', measure);
  f.Give.addEventListener('click', give);
  f.Copy.addEventListener('click', copy);
  f.Example.addEventListener('click', () => { f.Sheet.value = EXAMPLE; changed(); f.Sheet.focus(); f.Sheet.setSelectionRange(0, 0); f.Sheet.scrollTop = 0; });
  document.addEventListener('studio:file', (e) => { picked = e.detail; if (loaded) renderApp(); });
  document.addEventListener('studio:folder', () => { picked = null; if (loaded) renderApp(); });
  document.addEventListener('studio:panel-tab', (e) => {
    if (e.detail === 'formulas') open(); else { line = null; renderLine(); }
  });
  // An app was opened, closed, connected or let go.
  S.drawFormulas = () => { if (loaded && !$('formulaPane').hidden) renderApp(); };
  if (prefs.pack) loadPacks().catch(() => {}); // the AI is told about it from the start
  if (state.layout.log && state.layout.panelTab === 'formulas') open();
})();
