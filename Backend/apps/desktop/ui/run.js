// Taricha — the picked file: what is in it, running it in a
// command-line tool, opening it in its own app, and the Output tab.
// The Rust core reads and runs (file_info, run_file, stop_run, open_file); a
// run starts only from a click here. Uses helpers from state.js.

(function () {
  const S = window.studio;
  const card = $('fileCard');
  const output = $('outputBody');

  let file = null;       // the Explorer entry shown
  let info = null;       // its file_info, null while loading
  let problem = '';      // why file_info or Open failed
  let running = null;    // { name, verb, started }
  let last = null;       // { name, report } or { name, error }
  let tick = 0;

  /*── The card under the file tree ──*/
  async function show(entry) {
    file = entry;
    info = null;
    problem = '';
    renderCard();
    if (!entry) return;
    try {
      const got = await invoke('file_info', { path: entry.path });
      if (file === entry) info = got;
    } catch (e) {
      if (file === entry) problem = errText(e);
    }
    renderCard();
  }

  function renderCard() {
    card.hidden = !file;
    if (!file) { card.replaceChildren(); return; }
    const kids = [el('h3', { class: 'file-card-name', title: file.path }, file.name)];
    if (!info && !problem) kids.push(el('p', { class: 'hint' }, 'Reading…'));
    if (problem) kids.push(el('p', { class: 'inline-error', role: 'alert' }, problem));
    if (info) {
      if (info.summary) {
        kids.push(el('p', { class: 'hint' }, info.summary.kind),
          el('dl', { class: 'file-facts' }, info.summary.facts.map(([k, v]) => [el('dt', {}, k), el('dd', { title: v }, v)]).flat()));
      }
      if (info.unreadable) kids.push(el('p', { class: 'hint' }, `Couldn't read it: ${info.unreadable}.`));
      const ready = info.runs.filter((r) => r.program);
      const buttons = ready.map((r, i) => el('button', {
        type: 'button', class: 'button' + (i === 0 ? ' primary' : ''), 'data-key': `run-${r.id}`,
        disabled: Boolean(running), title: r.program, onclick: () => run(r, file),
      }, r.verb));
      if (info.opens_in) {
        buttons.push(el('button', { type: 'button', class: 'button', 'data-key': 'open', onclick: () => open(file) }, `Open in ${info.opens_in}`));
      }
      if (S.editor.fits(file.name)) buttons.push(el('button', { type: 'button', class: 'button', 'data-key': 'edit', onclick: () => S.editor.open(file.path) }, 'Edit here'));
      if (/\.csv$/i.test(file.name)) buttons.unshift(el('button', { type: 'button', class: 'button', 'data-key': 'graph', onclick: () => graph(file) }, 'Show graph'));
      if (ready.some((r) => ['blender', 'studio'].includes(r.tool) && r.verb.startsWith('Convert')) && /\.(stl|obj|ply)$/i.test(file.name)) kids.push(el('p', { class: 'hint' }, 'Converting counts the numbers in this file as millimetres.'));
      if (buttons.length) kids.push(el('div', { class: 'file-actions' }, buttons));
      const needs = [...new Set(info.runs.filter((r) => !r.program).map((r) => toolName(r.tool)))];
      if (needs.length) kids.push(el('p', { class: 'hint' }, `Install ${needs.join(' or ')} to run this file from here.`));
      if (running && ready.length) kids.push(el('p', { class: 'hint' }, `${running.name} is still running.`));
      if (!buttons.length && !needs.length && !info.summary && !info.unreadable) {
        kids.push(el('p', { class: 'hint' }, 'No bridge runs or opens this kind of file.'));
      }
    }
    redraw(card, kids);
  }

  async function open(entry) {
    try {
      await invoke('open_file', { path: entry.path });
      S.showStatus(`Opening ${entry.name}`);
    } catch (e) {
      problem = `Couldn't open it: ${errText(e)}`;
      renderCard();
    }
  }

  /*── A table as a graph ──*/
  async function graph(entry) {
    if (running) return;
    try {
      const table = await invoke('table_read', { path: entry.path });
      if (!table.columns.some((c, i) => table.rows.some((r) => r[i] != null))) throw new Error('its first line has to name the columns, with the numbers below them');
      last = null;
      S.setPanelTab('output');
      drawTable(entry.name, table);
    } catch (e) {
      problem = `Couldn't draw it: ${errText(e)}`;
      renderCard();
    }
  }

  function drawTable(name, { columns, rows, all }) {
    const numbers = columns.map((c, i) => [c, i]).filter(([, i]) => rows.some((r) => r[i] != null));
    const choose = (id, picked) => { const s = el('select', { id }, numbers.map(([c, i]) => el('option', { value: i }, c))); s.value = String(picked); return s; };
    const across = choose('graphX', numbers[0][1]);
    const up = choose('graphY', (numbers[1] || numbers[0])[1]);
    const box = el('div', { class: 'graph' });
    const draw = () => box.replaceChildren(...plot(rows.map((r) => [r[across.value], r[up.value]]).filter(([x, y]) => x != null && y != null), columns[across.value], columns[up.value]));
    across.addEventListener('change', draw);
    up.addEventListener('change', draw);
    output.replaceChildren(
      el('div', { class: 'run-head' }, el('span', { class: 'run-state' }, name), el('label', { for: 'graphY' }, 'Show'), up, el('label', { for: 'graphX' }, 'against'), across,
        el('span', { class: 'hint' }, rows.length < all ? `${rows.length} of ${all} rows` : `${all} rows`)), box);
    draw();
  }

  // Round steps for an axis: 1, 2 or 5 times a power of ten.
  function ticks(low, high, about) {
    const rough = (high - low) / about, ten = 10 ** Math.floor(Math.log10(rough));
    const step = [1, 2, 5, 10].map((n) => n * ten).find((s) => s >= rough);
    const at = [];
    for (let i = Math.ceil(low / step - 1e-9); i * step <= high + step * 1e-9; i += 1) at.push(i * step);
    return at;
  }

  // One line on one axis, with the nearest point read out.
  function plot(points, xName, yName) {
    if (!points.length) return [el('p', { class: 'hint' }, 'These columns have no numbers in the same rows.')];
    const W = Math.max(320, output.clientWidth - 24), H = 200, L = 64, R = 12, T = 10, B = 24;
    const range = (n) => {
      const lo = points.reduce((a, p) => Math.min(a, p[n]), Infinity), hi = points.reduce((a, p) => Math.max(a, p[n]), -Infinity);
      return lo === hi ? [lo - (Math.abs(lo) || 1) / 2, hi + (Math.abs(hi) || 1) / 2] : [lo, hi];
    };
    const [x0, x1] = range(0), [y0, y1] = range(1);
    const X = (v) => L + (v - x0) / (x1 - x0) * (W - L - R), Y = (v) => H - B - (v - y0) / (y1 - y0) * (H - T - B);
    const say = (v) => String(Number(v.toPrecision(5)));
    const svg = (tag, attrs, ...kids) => { const n = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v); n.append(...kids); return n; };
    const dot = svg('circle', { r: 4, class: 'graph-dot', visibility: 'hidden' });
    const rule = svg('line', { y1: T, y2: H - B, class: 'graph-rule', visibility: 'hidden' });
    const says = el('p', { class: 'hint graph-says', role: 'status' });
    const best = points.reduce((a, p) => (Math.abs(p[1]) > Math.abs(a[1]) ? p : a));
    const rest = `Largest ${yName}: ${say(best[1])}, at ${xName} ${say(best[0])}`;
    let at = -1;
    const show = (i) => {
      at = i;
      for (const n of [dot, rule]) n.setAttribute('visibility', i < 0 ? 'hidden' : 'visible');
      if (i < 0) { says.textContent = rest; return; }
      const [x, y] = points[i];
      dot.setAttribute('cx', X(x)); dot.setAttribute('cy', Y(y));
      rule.setAttribute('x1', X(x)); rule.setAttribute('x2', X(x));
      says.textContent = `${xName} ${say(x)}: ${yName} ${say(y)}`;
    };
    const chart = svg('svg', { width: W, height: H, viewBox: `0 0 ${W} ${H}`, class: 'graph-svg', style: `width:${W}px;height:${H}px`, tabindex: 0, role: 'img', 'aria-label': `${yName} against ${xName}. ${rest}. Arrow keys read the points.` },
      ...ticks(y0, y1, 4).flatMap((v) => [svg('line', { x1: L, x2: W - R, y1: Y(v), y2: Y(v), class: 'graph-grid' }), svg('text', { x: L - 8, y: Y(v) + 4, 'text-anchor': 'end' }, say(v))]),
      ...ticks(x0, x1, 7).map((v) => svg('text', { x: X(v), y: H - 6, 'text-anchor': 'middle' }, say(v))),
      svg('path', { class: 'graph-line', d: points.map(([x, y], i) => `${i ? 'L' : 'M'}${X(x).toFixed(1)} ${Y(y).toFixed(1)}`).join('') }), rule, dot);
    chart.addEventListener('pointermove', (e) => {
      const x = e.clientX - chart.getBoundingClientRect().left;
      show(points.reduce((a, p, i) => (Math.abs(X(p[0]) - x) < Math.abs(X(points[a][0]) - x) ? i : a), 0));
    });
    chart.addEventListener('pointerleave', () => show(-1));
    chart.addEventListener('blur', () => show(-1));
    chart.addEventListener('keydown', (e) => {
      const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key];
      if (!step) return;
      e.preventDefault();
      show(Math.min(Math.max(at + step, 0), points.length - 1));
    });
    show(-1);
    return [chart, says];
  }

  /*── Running ──*/
  async function run(option, entry) {
    if (running) { S.showStatus(`${running.name} is still running. Wait for it or click Stop.`, true); return; }
    running = { name: entry.name, verb: option.verb, started: Date.now() };
    last = null;
    S.setPanelTab('output');
    renderCard();
    renderOutput();
    tick = setInterval(renderTime, 1000);
    try {
      last = { name: entry.name, report: await invoke('run_file', { id: option.id, path: entry.path }) };
    } catch (e) {
      last = { name: entry.name, error: errText(e) };
    }
    clearInterval(tick);
    running = null;
    const r = last.report;
    S.showStatus(r ? `${entry.name} ${r.outcome}` : `${entry.name} didn't start`, !(r && r.ok));
    renderOutput();
    renderCard();
    // Show new files in the tree, and the new log line.
    if (r && r.files.length) {
      const folder = parentOf(entry.path);
      if (state.explorer.listings.has(folder)) loadListing(folder);
    }
    S.refresh();
  }

  function stop() { invoke('stop_run', {}).catch((e) => S.showStatus(errText(e), true)); }

  const seconds = (ms) => { const s = Math.round(ms / 1000); return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; };
  function renderTime() { const t = $('runTime'); if (t && running) t.textContent = seconds(Date.now() - running.started); }

  function renderOutput() {
    if (running) {
      output.replaceChildren(el('div', { class: 'run-head' },
        el('span', { class: 'run-state is-wait', role: 'status' }, `${running.name}: running`),
        el('span', { id: 'runTime', class: 'hint' }, '0 s'),
        el('button', { type: 'button', class: 'button', onclick: stop }, 'Stop')),
      el('p', { class: 'hint' }, 'What the program prints appears here when it ends.'));
      return;
    }
    if (!last) {
      output.replaceChildren(el('p', { class: 'hint' }, 'Pick a file in the Explorer and run it. What the program prints appears here.'));
      return;
    }
    if (last.error) {
      output.replaceChildren(el('p', { class: 'run-state is-err', role: 'alert' }, `${last.name} didn't start: ${last.error}`));
      return;
    }
    const r = last.report;
    const code = r.outcome === 'failed' && r.exit_code != null ? ` (exit code ${r.exit_code})` : '';
    const text = (label, body, cls) => body.trim() ? [el('h3', { class: 'run-label' }, label), el('pre', { class: `run-text ${cls}`, tabindex: '0', 'aria-label': label }, body.trimEnd())] : [];
    output.replaceChildren(
      el('div', { class: 'run-head' },
        el('span', { class: `run-state ${r.ok ? 'is-ok' : 'is-err'}`, role: 'status' }, `${last.name}: ${r.outcome}${code}`),
        el('span', { class: 'hint' }, seconds(r.seconds * 1000))),
      el('p', { class: 'run-command', title: `Ran in ${r.folder}` }, r.command),
      ...(r.files.length ? [el('p', { class: 'hint' }, `New or changed files: ${r.files.map(baseOf).join(', ')}`)] : []),
      ...text('Errors and warnings', r.stderr, r.ok ? '' : 'is-err'),
      ...text('Output', r.stdout, ''),
      ...(r.stdout.trim() || r.stderr.trim() ? [] : [el('p', { class: 'hint' }, 'The program printed nothing.')]));
  }

  S.runFile = run;
  document.addEventListener('studio:file', (e) => show(e.detail));
  document.addEventListener('studio:folder', () => show(null));
  renderOutput();
})();
