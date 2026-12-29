// Taricha — Connections: apps on the same work at once. One
// app can go to several, and those on to others: the links of one connection
// share a group. The Connections tab of the bottom panel (the picture is drawn
// by shapes.js; beside it what the picked line, or its whole shape, passes to
// the apps at its ends: files, parts and formulas, one way or both ways) and the
// dialog that sets a connection up. A line is two apps; each file on it, and the
// parts, is a link of its own in the Rust core, which does the work (conn_*
// commands). A connection starts only from a click here. Uses helpers from
// state.js.

(function () {
  const S = window.studio;
  const nameOf = (id) => (id === 'file' ? 'Any file' : toolName(id));
  const tool = (id) => state.tools.find((t) => t.id === id);
  const STATES = { off: 'Off', waiting: 'Waiting', working: 'Working', live: 'Live', error: 'Problem' };

  let views = [];
  let targets = [];
  const parts = new Map();     // link id -> what is shown of it beside the picture
  const extra = [];            // apps the user put beside the shapes to connect them
  const cutOff = new Map();    // "from>to" -> the links taken away there, so choosing it again brings them back
  let picked = null;           // the id of the line shown beside the picture, null while that panel is closed
  let whole = null;            // the group whose lines are shown together instead of one
  let changing = 0;            // changes on their way to the core: its list is older than the picture
  const starting = new Set();  // links whose Start was clicked, the apps are opening

  // A connection as the user sees it: all links of one group, in order.
  const groupOf = (v) => v.group || v.id;
  function groups() {
    const all = new Map();
    for (const v of views) all.set(groupOf(v), [...(all.get(groupOf(v)) || []), v]);
    return all;
  }
  const sourceName = (v) => (v.from === 'file' ? baseOf(v.file) : nameOf(v.from));
  function groupName(links) {
    const [first, ...rest] = new Set(links.flatMap((v) => [sourceName(v), nameOf(v.to)]));
    return `${first} – ${rest.join(', ')}`;
  }
  const linkName = (v) => `${sourceName(v)}${v.file && v.from !== 'file' ? ` (${baseOf(v.file)})` : ''} – ${nameOf(v.to)}`;

  /*── The list ──*/
  let loading = false, again = false, asked = false;

  // Which apps take formulas: for the picture, and for a connection that runs.
  function askFormulas() {
    if (asked || !views.length) return;
    if (prefs.loadLate && !shown() && !views.some(isUp)) return;
    asked = true;
    S.formulas.load().then(S.drawConnections);
  }
  const shown = () => state.layout.log && state.layout.panelTab === 'connections';

  async function load() {
    if (loading || changing || S.dragging) { again = true; return; }
    loading = true;
    try {
      do {
        again = false;
        const now = await invoke('conn_list');
        if (changing || S.dragging) { again = true; break; }
        views = now;
        askFormulas();
        render();
      } while (again && !changing);
    } catch (e) {
      S.showStatus(`Couldn't read the connections: ${errText(e)}`, true);
    }
    loading = false;
  }

  // Show a change at once, then let the core make it.
  async function change(next, run) {
    views = next;
    changing += 1;
    render();
    try { return await run(); } finally {
      changing -= 1;
      if (!changing) load();
    }
  }

  // Around the shape in the order the lines go, so they rarely cross.
  function inOrder(apps, links) {
    const next = (key) => links.flatMap((v) => (keyOf(v) === key ? [v.to] : v.to === key ? [keyOf(v)] : []));
    const count = (key) => new Set(next(key)).size;
    const left = new Set([...apps.keys()].sort((a, b) => count(a) - count(b)));
    const order = [];
    const walk = (key) => {
      if (!left.delete(key)) return;
      order.push(apps.get(key));
      next(key).forEach(walk);
    };
    while (left.size) walk([...left][0]);
    return order;
  }

  const keyOf = (v) => (v.from === 'file' ? `file:${v.file}` : v.from);
  const keyName = (key) => (key.startsWith('file:') ? baseOf(key) : nameOf(key));
  const isUp = (v) => v.state !== 'off';
  const OFF = { state: 'off', message: '', output: '', controls: [], moving: false };
  const inWords = (list) => (list.length > 1 ? `${list.slice(0, -1).join(', ')} and ${list[list.length - 1]}` : list[0] || '');

  /*── Lines: two apps with everything that goes between them ──*/
  const seats = new Map();   // two apps -> their order, as first drawn, so nothing swaps places
  const pairKey = (a, b) => [a, b].sort().join('|');
  const lineId = (v) => `${groupOf(v)}|${pairKey(keyOf(v), v.to)}`;
  // For a file the end is its path, for the prefs too.
  const notes = (p) => [`${p.a}>${p.b}`, `${p.b}>${p.a}`];
  const takesFormulas = (p) => Array.isArray(prefs.lineFormulas) && prefs.lineFormulas.some((k) => notes(p).includes(k));
  const chosenBoth = (p) => notes(p).some((k) => prefs.lineWays?.[k] === 'both');

  // way: 'ab', 'ba' or 'both'. dirs: where it goes, the way it was drawn first.
  function linesOf(links) {
    const all = new Map();
    for (const v of links) {
      const id = lineId(v), two = pairKey(keyOf(v), v.to);
      if (!seats.has(two)) seats.set(two, [keyOf(v), v.to]);
      const [a, b] = seats.get(two);
      if (!all.has(id)) all.set(id, { id, two, group: groupOf(v), a, b, links: [] });
      all.get(id).links.push(v);
    }
    for (const p of all.values()) {
      const from = keyOf(p.links[0]), to = p.links[0].to;
      const back = chosenBoth(p) || p.links.some((v) => keyOf(v) !== from);
      p.way = back ? 'both' : from === p.a ? 'ab' : 'ba';
      p.dirs = [{ group: p.group, from, to }, ...(back ? [{ group: p.group, from: to, to: from }] : [])];
      p.name = back ? `${keyName(p.a)} and ${keyName(p.b)}, both ways` : `${keyName(from)} to ${keyName(to)}`;
    }
    return [...all.values()];
  }
  const goes = (v, d) => keyOf(v) === d.from && v.to === d.to;
  const linksIn = (d) => linksOf(d.group).filter((v) => goes(v, d));

  // The most important of what its links do.
  const RANK = ['error', 'live', 'working', 'waiting', 'off'];
  const stateOf = (v) => (starting.has(v.id) ? 'waiting' : v.problem ? 'error' : v.state);
  const mainLink = (links) => [...links].sort((x, y) => RANK.indexOf(stateOf(x)) - RANK.indexOf(stateOf(y)))[0];

  function render() {
    if (S.dragging) { again = true; return; }   // drawn when the mouse is let go
    const all = [...groups()].map(([group, links]) => {
      const apps = new Map();
      for (const v of links) {
        apps.set(keyOf(v), { key: keyOf(v), name: sourceName(v), file: v.from === 'file' });
        if (!apps.has(v.to)) apps.set(v.to, { key: v.to, name: nameOf(v.to), file: false });
      }
      return {
        group, name: groupName(links), apps: inOrder(apps, links), on: links.some(isUp),
        busy: links.some((v) => starting.has(v.id)), stuck: !links.some(isUp) && links.every((v) => v.problem || v.fresh),
        lines: linesOf(links).map((p) => {
          const v = mainLink(p.links);
          return { id: p.id, a: p.a, b: p.b, way: p.way, name: p.name, state: stateOf(v), says: v.problem || (starting.has(v.id) ? 'Starting' : STATES[v.state] || v.state) };
        }),
      };
    });
    const used = new Set(all.flatMap((s) => s.apps.map((a) => a.key)));
    // Connected apps that are in no connection yet wait beside the shapes.
    const able = state.tools.filter((t) => t.connected && !used.has(t.id) && !isMissing(t) && (targets.includes(t.id) || t.id === 'vscode')).map((t) => t.id);
    const loose = [...new Set([...able, ...extra.filter((id) => !used.has(id))])].map((id) => ({ key: id, name: nameOf(id), file: false }));
    map.show(all, loose);
    show();
    for (const id of parts.keys()) if (!views.some((v) => v.id === id)) parts.delete(id);
    $('connEmpty').hidden = views.length > 0;
    follow();
  }

  const partOf = (id) => {
    if (!parts.has(id)) parts.set(id, makeLink(id));
    return parts.get(id);
  };
  // The picked line, also after its shape became another one.
  function pickedLine() {
    if (!picked) return undefined;
    const all = linesOf(views), two = picked.slice(picked.indexOf('|') + 1);
    return all.find((p) => p.id === picked) || all.find((p) => p.two === two);
  }
  function show() {
    const p = pickedLine();
    picked = p ? p.id : null;
    map.pick(picked);
    if (p) panel.show(p);
    if (Boolean(p) !== panel.node.isConnected) $('connDetail').replaceChildren(...(p ? [panel.node] : []));
  }
  function pick(id, all = false) {
    if (id !== picked) $('connDetail').scrollTop = 0;
    picked = id;
    whole = all ? pickedLine()?.group : null;
    show();
  }
  function closePanel() {
    const line = map.lineNode(picked);
    picked = whole = null;
    show();
    line?.focus();
  }
  $('connDetail').addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); closePanel(); } });
  const pickLink = (id) => { const v = views.find((x) => x.id === id); if (v) pick(lineId(v)); };

  const badgeOf = (badge, state, busy) => {
    badge.textContent = busy ? 'Starting' : STATES[state] || state;
    badge.className = `conn-badge is-${busy ? 'waiting' : state}`;
  };

  // Put these in the node, in this order. What is there already isn't taken
  // out, or a slider would slip out of the user's hand.
  function fill(node, list) {
    for (const n of [...node.children]) if (!list.includes(n)) n.remove();
    list.forEach((n, i) => { if (node.children[i] !== n) node.insertBefore(n, node.children[i] || null); });
  }

  /*── What goes along: the same for one line and for a whole shape ──*/
  // What an app takes from another one, asked once: { parts, files }, or null
  // until that is known.
  const known = new Map();
  function takes(from, to) {
    const key = `${appId(from)}>${to}`;
    if (!known.has(key)) {
      known.set(key, null);
      invoke('conn_ways', { from: appId(from), to }).then((got) => { if (got) { known.set(key, got); S.drawConnections(); } }).catch(() => {});
    }
    return known.get(key);
  }
  function canGo(from, to) {
    if (appId(from) === 'file' || appId(to) === 'file') return appId(to) !== 'file';
    const got = takes(from, to);
    return S.formulas.live(from) || (got ? got.parts || got.files.length > 0 : targets.includes(to));
  }
  const sendsParts = (d) => partsGo(d.from, d.to) && takes(d.from, d.to)?.parts !== false;

  function noteWay(p, both) {
    const all = { ...prefs.lineWays };
    for (const k of notes(p)) delete all[k];
    if (both) all[notes(p)[0]] = 'both';
    savePrefs({ lineWays: all });
  }

  // way: 'ab', 'ba', 'both', or 'drawn' for one way as it was drawn.
  async function setWay(ps, way) {
    const { group } = ps[0];
    const todo = [], stay = [];
    for (const p of ps) {
      const want = way === 'drawn' ? (p.dirs[0].from === p.a ? 'ab' : 'ba') : way;
      if (want === p.way) continue;
      if (want === 'both' && !(canGo(p.a, p.b) && canGo(p.b, p.a))) { stay.push(p.name); continue; }
      const dirs = [{ from: p.a, to: p.b }, { from: p.b, to: p.a }].filter((d) => want === 'both' || d.from === p[want[0]]);
      const kept = p.links.filter((v) => dirs.some((d) => goes(v, d)));
      const add = [];
      for (const d of dirs) {
        if (kept.some((v) => goes(v, d))) continue;
        const back = await bringBack(d.from, d.to, kept);
        // Parts go back by themselves only where parts go, not where a file does.
        add.push(...back.filter((v) => v.file || !kept.length || kept.some((o) => !o.file) || cutOff.has(`${d.from}>${d.to}`)));
      }
      if (!kept.length && !add.length) {
        S.showStatus(`Nothing goes from ${keyName(dirs[0].from)} to ${keyName(dirs[0].to)} yet. Choose Both ways and add a file for ${keyName(dirs[0].to)} first`, true);
        show();
        return;
      }
      todo.push({ p, both: want === 'both', was: chosenBoth(p), off: p.links.filter((v) => !kept.includes(v)), add });
    }
    for (const x of todo) { remember(x.off); noteWay(x.p, x.both); }
    const off = todo.flatMap((x) => x.off.map((v) => v.id)), add = todo.flatMap((x) => x.add);
    let next = '';
    if (off.length || add.length) {
      // One save: the core then takes what came that way out of the app again.
      if (await saveLinks(linksOf(group), (old) => [...old.filter((v) => !off.includes(v.id)), ...add])) {
        for (const v of add) cutOff.delete(`${keyOf(v)}>${v.to}`);
        // Only a click on Start starts it, also beside something that runs already.
        if (add.length) next = `Click Start to send to ${inWords([...new Set(add.map((v) => nameOf(v.to)))])} too`;
      } else for (const x of todo) noteWay(x.p, x.was);
    }
    render();
    if (stay.length) S.showStatus(`${inWords(stay)} can only go one way`);
    else if (next) S.showStatus(next);
  }

  // Take these off their lines. A line without anything on it would be gone.
  async function takeOff(links) {
    const group = groupOf(links[0]);
    const off = [], stay = [];
    for (const p of linesOf(linksOf(group))) {
      const mine = p.links.filter((v) => links.some((o) => o.id === v.id));
      if (!mine.length) continue;
      if (mine.length === p.links.length) { stay.push(p.name); continue; }
      off.push(...mine.map((v) => v.id));
      if (p.way === 'both') noteWay(p, true);   // also when nothing but formulas goes back now
    }
    if (off.length) await saveLinks(linksOf(group), (old) => old.filter((v) => !off.includes(v.id)));
    show();
    if (stay.length) S.showStatus(`${inWords(stay)}: nothing else goes along there. To end that, cut the line instead`, true);
    if (document.activeElement === document.body) panel.focus();   // the button is gone
  }

  async function setParts(dirs, on) {
    if (!on) { await takeOff(dirs.flatMap(linksIn).filter((v) => !v.file)); return; }
    const found = await Promise.all(dirs.filter((d) => !linksIn(d).some((v) => !v.file))
      .map((d) => checked({ id: '', from: d.from, to: d.to, file: '', unit: 'mm', up: '', all: true })));
    const add = found.filter((x) => x.link).map(freshLink);
    if (add.length) await saveLinks(linksOf(dirs[0].group), (old) => [...old, ...add]);
    show();
    const bad = found.find((x) => x.why);
    if (bad) S.showStatus(bad.why, true);
  }
  function setAll(dirs, all) {
    const ids = dirs.flatMap(linksIn).filter((v) => !v.file).map((v) => v.id);
    // The core begins again with other parts, and that takes a click on Start.
    saveLinks(linksOf(dirs[0].group), (old) => old.map((v) => (ids.includes(v.id) && v.all !== all ? { ...v, ...OFF, all } : v)));
  }

  // The file picked in the Explorer, or the one open in the app the line comes
  // from, goes to each app that can use it.
  async function addFile(dirs, all = false) {
    const { group } = dirs[0];
    const chosen = state.explorer.selected;
    const open = [...new Set(dirs.map((d) => d.from))].filter((id) => tool(id)?.live).map((id) => invoke('conn_open_file', { tool_id: id }).catch(() => null));
    const files = [...new Set([chosen && !chosen.is_dir ? chosen.path : null, ...await Promise.all(open)])].filter(Boolean);
    let why = '';
    for (const file of files) {
      const old = linksOf(group);
      const want = [];
      for (const d of dirs) {
        const c = { id: '', from: appId(d.from), to: d.to, file, unit: 'mm', up: '', all: false };
        if ([...old, ...want].some((v) => v.from === c.from && v.to === c.to && v.file === file)) continue;
        if (comesBack(c, [...old, ...want])) why ||= `${baseOf(file)} already goes to ${keyName(d.from)}. Choose another one`;
        else want.push(c);
      }
      const found = await Promise.all(want.map(checked));
      const good = found.filter((x) => x.link);
      if (!good.length) { why ||= found.find((x) => x.why)?.why || ''; continue; }
      if (!all && good[0].plan.needs_unit) { openForm([], old, good[0].link); return; }
      const bad = [...new Set(want.filter((c, i) => found[i].why).map((c) => nameOf(c.to)))];
      const unit = good.some((x) => x.plan.needs_unit) ? ' It counts as millimetres: Edit in the menu of a line changes that.' : '';
      await saveLinks(linksOf(group), (now) => [...now, ...good.map(freshLink)],
        `${baseOf(file)} goes to ${inWords([...new Set(good.map((x) => nameOf(x.link.to)))])}.${bad.length ? ` ${inWords(bad)} can't use it.` : ''}${unit}`);
      return;
    }
    if (all) { S.showStatus(why || 'Pick a file in the Explorer first, one that is not passed yet', true); return; }
    await openForm([], linksOf(group), { from: appId(dirs[0].from), to: dirs[0].to, file: '', unit: 'mm', all: false });
    formError(why);
    form.file.focus();
  }

  /*── Formulas along a line ──*/
  const sent = new Map();       // app -> whether it may send back, for the last time a line sent it the sheet
  const sending = new Set();
  const ours = new Set();       // apps that follow the sheet because of a line
  let leftFor = null;           // the line the Formulas tab was opened for
  const isOpen = (id) => Boolean(tool(id)?.connected && tool(id).live);
  const followers = (ps) => [...new Set(ps.flatMap((p) => p.dirs.flatMap((d) => [d.to, d.from])))].filter((id) => S.formulas.live(id));

  // Those the user made in the app itself, or in a script that goes along the
  // line. Where it goes is kept as from>to.
  const wayKey = (d) => `${d.from}>${d.to}`;
  const ownOn = (d) => Array.isArray(prefs.lineOwn) && prefs.lineOwn.includes(wayKey(d));
  // One way, but the numbers may be changed at the other end too. The parts still go one way.
  const backOn = (d) => d.p.way === 'both' || (Array.isArray(prefs.lineOwnBack) && prefs.lineOwnBack.includes(wayKey(d)));
  const ownFrom = (d) => (S.formulas.live(d.from) ? [{ key: d.from, id: d.from }]
    : [...new Set(linksIn(d).map((v) => v.file).filter((x) => x && S.formulas.takes(x)))].map((path) => ({ key: `file:${path}`, path })));
  const ownDirs = (ps) => ps.flatMap((p) => p.dirs.filter((d) => ownFrom(d).length).map((d) => ({ ...d, p })));

  function noteFormulas(ps, on) {
    const others = (Array.isArray(prefs.lineFormulas) ? prefs.lineFormulas : []).filter((k) => !ps.some((p) => notes(p).includes(k)));
    savePrefs({ lineFormulas: on ? [...others, ...ps.map((p) => notes(p)[0])] : others });
  }

  // app -> whether what is changed there comes back, by the lines given.
  function wanted(ps) {
    const want = new Map();
    for (const p of ps) {
      const letIn = ownDirs([p]).filter((d) => ownOn(d) && backOn(d)).map((d) => d.to);
      for (const id of followers([p])) want.set(id, want.get(id) || p.way === 'both' || id === p.dirs[0].from || letIn.includes(id));
    }
    return want;
  }

  // Send the sheet to the apps of the lines that are on, once each time an app
  // is open or a line is started: after a mistake, or the user's Stop in the
  // Formulas tab, it isn't sent again by itself.
  function follow() {
    const up = linesOf(views).filter((p) => p.links.some(isUp));
    const want = wanted(up.filter(takesFormulas)), from = new Map(), toFiles = new Set(), later = new Set();
    for (const d of ownDirs(up).filter(ownOn)) {
      const back = backOn(d);
      for (const s of ownFrom(d)) from.set(s.key, { ...s, back: !s.path && (back || Boolean(from.get(s.key)?.back)) });
      if (!S.formulas.live(d.to)) { toFiles.add(d.to); continue; }
      if (!want.has(d.to)) later.add(d.to);   // sent when the first ones are in the sheet
      want.set(d.to, want.get(d.to) || back);
    }
    S.formulas.own([...from.values()], [...toFiles]);
    const gone = [...ours].filter((id) => !want.has(id));
    for (const id of gone) { ours.delete(id); sent.delete(id); }
    if (gone.length) S.formulas.stop(gone);
    const now = [];
    for (const [id, back] of want) {
      if (!isOpen(id)) { sent.delete(id); continue; }
      if (later.has(id) && !sent.has(id) && !S.formulas.ready()) continue;
      const on = S.formulas.on(id);
      if (on) ours.add(id);
      if (on && S.formulas.both(id) === back) sent.set(id, back);
      else if (sent.get(id) !== back && (on || sending.has(id) || !sent.has(id))) now.push(id);
    }
    if (!now.length) return Promise.resolve();
    for (const id of now) { sent.set(id, want.get(id)); ours.add(id); sending.add(id); }
    return S.formulas.send(now, now.filter((id) => !want.get(id))).then(() => {
      for (const id of now) sending.delete(id);
      S.drawConnections();
    });
  }

  // Throws when an app that is open didn't take them.
  async function useFormulas(ids, on) {
    const ps = linesOf(views).filter((p) => ids.includes(p.id) && followers([p]).length);
    noteFormulas(ps, on);
    if (on) for (const id of followers(ps)) if (!sending.has(id)) sent.delete(id);
    const done = follow();
    show();
    await done;
    const not = on ? followers(ps.filter((p) => p.links.some(isUp))).filter((id) => isOpen(id) && !S.formulas.on(id) && !sending.has(id)) : [];
    if (not.length) throw new Error(`${inWords(not.map(nameOf))} didn't take the formulas. Look in the Formulas tab whether a line has a mistake`);
  }

  function useOwn(d, on) {
    savePrefs({ lineOwn: [...(Array.isArray(prefs.lineOwn) ? prefs.lineOwn : []).filter((k) => k !== wayKey(d)), ...(on ? [wayKey(d)] : [])] });
    if (on && !sending.has(d.to)) sent.delete(d.to);
    follow();
    show();
  }

  function useBack(d, on) {
    savePrefs({ lineOwnBack: [...(Array.isArray(prefs.lineOwnBack) ? prefs.lineOwnBack : []).filter((k) => k !== wayKey(d)), ...(on ? [wayKey(d)] : [])] });
    follow();
    show();
  }

  function ownSays(d) {
    if (!ownOn(d)) return '';
    if (!d.p.links.some(isUp)) return 'They go along when the line is started.';
    const from = ownFrom(d).map((s) => S.formulas.source(s.key)).filter(Boolean), to = nameOf(d.to);
    const error = from.find((s) => s.error)?.error;
    if (error) return error;
    const count = from.reduce((n, s) => n + s.count, 0), plain = from.reduce((n, s) => n + s.plain, 0), kept = from.flatMap((s) => s.kept);
    if (!count && !kept.length) return 'Reading the formulas.';
    const wrong = S.formulas.mistake(), file = S.formulas.file(d.to);
    return [
      wrong ? `Nothing is sent: line ${wrong.line} in the Formulas tab has a mistake.`
        : file ? file.error || (file.path ? `${count} line${count === 1 ? '' : 's'} in ${baseOf(file.path)} for ${to}.` : '')
          : S.formulas.on(d.to) ? `${count} line${count === 1 ? '' : 's'} sent to ${to}, and again at each change.` : `Open ${to} to send them there.`,
      plain ? `${plain} went as ${plain === 1 ? 'its' : 'their'} number, because the formula works only in ${keyName(d.from)}.` : '',
      kept.length ? `Left out, because the sheet has the name already: ${kept.join(', ')}.` : '',
    ].filter(Boolean).join(' ');
  }

  function waySays(ps) {
    const want = [...wanted(ps)];
    const back = want.filter(([, b]) => b).map(([id]) => nameOf(id)), only = want.filter(([, b]) => !b).map(([id]) => nameOf(id));
    if (!back.length) return `A number changed in ${inWords(only)} doesn't come back.`;
    return `A number changed in ${inWords(back)} comes back into the sheet${only.length ? `, one changed in ${inWords(only)} doesn't` : ''}.`;
  }

  function chooseFormulas(ids) {
    const ps = linesOf(views).filter((p) => ids.includes(p.id));
    const apps = followers(ps);
    leftFor = { id: picked, all: Boolean(whole) };
    if (!apps.length) { S.formulas.open(ps[0].dirs[0].to); return; }
    S.formulas.openFor({
      to: apps[0], apps, name: ps.length > 1 ? groupName(linksOf(ps[0].group)) : ps[0].name, way: waySays(ps),
      used: ps.some(takesFormulas), use: () => useFormulas(ids, true), stop: () => useFormulas(ids, false),
    });
  }

  function formulaSays(ps) {
    const apps = followers(ps), marked = ps.filter(takesFormulas);
    if (!apps.length) return `${inWords([...new Set(ps.flatMap((p) => p.dirs.map((d) => keyName(d.to))))])} can't follow the sheet by itself. The Formulas tab saves a file for it.`;
    if (!marked.length) return `${inWords(apps.map(nameOf))} can follow the formula sheet.`;
    const up = followers(marked.filter((p) => p.links.some(isUp)));
    if (!up.length) return `They go along when the ${ps.length > 1 ? 'shape' : 'line'} is started.`;
    const on = up.filter(S.formulas.on), shut = up.filter((id) => !isOpen(id)), rest = up.filter((id) => !on.includes(id) && !shut.includes(id));
    const wait = rest.filter((id) => sending.has(id)), not = rest.filter((id) => !sending.has(id));
    const back = on.filter(S.formulas.both), only = on.filter((id) => !back.includes(id));
    return [
      on.length ? `${inWords(on.map(nameOf))} follow${on.length > 1 ? '' : 's'} the formula sheet.` : '',
      ...on.map(S.formulas.use),
      back.length ? `A number changed in ${inWords(back.map(nameOf))} comes back.` : '',
      only.length ? `Nothing comes back from ${inWords(only.map(nameOf))}.` : '',
      wait.length ? `Sending the formulas to ${inWords(wait.map(nameOf))}.` : '',
      shut.length ? `Open ${inWords(shut.map(nameOf))} to send the formulas there.` : '',
      not.length ? `${inWords(not.map(nameOf))} do${not.length > 1 ? '' : 'es'}n't follow the sheet now. Click Choose formulas to send them again.` : '',
    ].filter(Boolean).join(' ');
  }

  /*── The panel beside the picture ──*/
  // One of a few, as radio buttons.
  function makeChoice(legend, name, chosen) {
    const head = el('legend', {}, legend);
    const node = el('fieldset', { class: 'conn-choice' }, head);
    const all = new Map();
    return {
      node,
      show(options, value) {
        for (const o of options) {
          if (!all.has(o.value)) {
            const input = el('input', { type: 'radio', name, value: o.value, onchange: () => chosen(o.value) }), text = el('span', {});
            all.set(o.value, { input, text, label: el('label', { class: 'conn-check' }, input, text) });
          }
          const { input, text } = all.get(o.value);
          text.textContent = o.label;
          input.checked = o.value === value;
          input.disabled = Boolean(o.disabled) && !input.checked;
        }
        fill(node, [head, ...options.map((o) => all.get(o.value).label)]);
      },
    };
  }

  // What goes to one app, or to all of the shape. dirs: from where to where.
  function makeSection() {
    let dirs = [], all = false;
    const title = el('h3', {});
    const check = el('input', { type: 'checkbox', onchange: () => setParts(dirs.filter(sendsParts), check.checked) });
    const which = el('select', { 'aria-label': 'Which parts', onchange: () => setAll(dirs, which.value === 'all') },
      el('option', { value: 'picked' }, 'Selected parts'), el('option', { value: 'all' }, 'All visible parts'));
    const partsRow = el('div', { class: 'conn-thing' }, el('label', { class: 'conn-check' }, check, 'Parts'), which);
    const partsBody = el('div', {}), files = el('div', {});
    const none = el('p', { class: 'hint' });
    const add = el('button', { type: 'button', class: 'button', onclick: () => addFile(dirs, all) }, 'Add a file');
    const hint = el('span', { class: 'hint' });
    const rows = new Map();   // file -> its row, when several lines may pass it
    // The core sends some whole names too, such as controldict.
    const ending = (e) => (/^[_/\\.]/.test(e) || e.length > 9 ? e : `.${e}`);

    function fileRow(file, links) {
      if (!rows.has(file)) {
        const row = { links, to: el('p', { class: 'hint' }) };
        row.node = el('div', { class: 'conn-link' }, el('div', { class: 'conn-link-head' }, el('span', { title: file }, baseOf(file)),
          el('button', { type: 'button', class: 'text-button', 'aria-label': `Remove ${baseOf(file)}`, onclick: () => takeOff(row.links) }, 'Remove')), row.to);
        rows.set(file, row);
      }
      const row = rows.get(file);
      row.links = links;
      row.to.textContent = `Goes to ${inWords([...new Set(links.map((v) => nameOf(v.to)))])}`;
      return row.node;
    }

    return {
      node: el('section', { class: 'conn-pass' }, title, partsRow, partsBody, files, none, el('div', { class: 'conn-thing' }, add, hint)),
      add,
      show(text, where, shape, alone) {
        dirs = where; all = shape;
        const links = dirs.flatMap(linksIn), parts = links.filter((v) => !v.file), able = dirs.filter(sendsParts);
        const busy = linksOf(dirs[0].group).some((v) => v.fresh);
        title.textContent = text;
        partsRow.hidden = !able.length;
        check.checked = parts.length > 0 && parts.length >= able.length;
        check.indeterminate = parts.length > 0 && parts.length < able.length;
        which.hidden = !parts.length;
        const value = parts.every((v) => v.all) ? 'all' : parts.some((v) => v.all) ? '' : 'picked';
        if (which.value !== value) which.value = value;
        check.disabled = which.disabled = add.disabled = busy;
        const own = links.filter((v) => v.file);
        if (shape) {
          for (const file of rows.keys()) if (!own.some((v) => v.file === file)) rows.delete(file);
          fill(partsBody, []);
          fill(files, [...new Set(own.map((v) => v.file))].map((file) => fileRow(file, own.filter((v) => v.file === file))));
        } else {
          const nodes = (list) => list.map((v) => { const part = partOf(v.id); part.show(v, alone); return part.node; });
          fill(partsBody, nodes(parts));
          fill(files, nodes(own));
        }
        none.hidden = links.length > 0;
        none.textContent = `Nothing goes to ${keyName(dirs[0].to)} yet.`;
        const got = shape ? null : takes(dirs[0].from, dirs[0].to);
        hint.hidden = !(got && got.files.length);
        if (!hint.hidden) {
          // At most eight endings are named; the rest are counted, or the hint runs off the panel.
          const endings = got.files.slice(0, 8).map(ending);
          const left = got.files.length > 8 ? [`${got.files.length - 8} more`] : [];
          hint.textContent = `${nameOf(dirs[0].to)} takes ${inWords([...endings, ...left])}`;
        }
      },
    };
  }

  const panel = (() => {
    let ps = [];
    const links = () => ps.flatMap((p) => linksOf(p.group).filter((v) => lineId(v) === p.id));
    const scope = makeChoice('Show', 'connScope', (value) => pick(picked, value === 'shape'));
    const name = el('span', {}), badge = el('span', { class: 'conn-badge' });
    const toggle = el('button', { type: 'button', class: 'button', onclick: () => (links().some(isUp) ? stop(links()) : start(links())) });
    const way = makeChoice('Direction', 'connWay', (value) => setWay(ps, value));
    const why = el('p', { class: 'hint' });
    const sections = [makeSection(), makeSection()];
    const box = el('div', {});
    const check = el('input', { type: 'checkbox', onchange: () => useFormulas(ps.map((p) => p.id), check.checked).catch((e) => S.showStatus(errText(e), true)) });
    const choose = el('button', { type: 'button', class: 'button', onclick: () => chooseFormulas(ps.map((p) => p.id)) });
    const says = el('p', { class: 'hint', role: 'status' });
    const sheet = el('section', { class: 'conn-pass' }, el('div', { class: 'conn-thing' }, el('label', { class: 'conn-check' }, check, 'Send formulas'), choose), says);
    const openMore = () => {
      const r = more.getBoundingClientRect();
      lineMenu(picked, r.left - 6, r.bottom - 2, more);
    };
    const more = el('button', {
      type: 'button', class: 'button', 'aria-haspopup': 'menu', onclick: openMore,
    }, 'Cut, edit and more');
    const shut = el('button', { type: 'button', class: 'icon-button', 'aria-label': 'Close this panel', title: 'Close (Esc)', onclick: closePanel }, '✕');
    const ownBox = el('div', {}), ownRows = new Map();
    // What most lines don't need. What is set in it shows in its title, also when it is shut.
    const now = el('span', { class: 'hint' });
    const head = el('summary', { onclick: () => savePrefs({ lineMore: !rest.open }) }, 'More options', now);
    const rest = el('details', { class: 'conn-more' }, head, scope.node, way.node, why, ownBox, more);
    let shown = '';
    function ownRow(d) {
      const key = wayKey(d);
      if (!ownRows.has(key)) {
        const row = {
          check: el('input', { type: 'checkbox', onchange: () => useOwn(row.d, row.check.checked) }),
          text: el('span', {}),
          back: el('input', { type: 'checkbox', onchange: () => useBack(row.d, row.back.checked) }),
          backText: el('span', {}),
          says: el('p', { class: 'hint', role: 'status' }),
        };
        row.backRow = el('label', { class: 'conn-check' }, row.back, row.backText);
        row.node = el('div', {}, el('label', { class: 'conn-check' }, row.check, row.text), row.backRow, row.says);
        ownRows.set(key, row);
      }
      const row = ownRows.get(key);
      row.d = d;
      row.check.checked = ownOn(d);
      const files = ownFrom(d).filter((s) => s.path).map((s) => baseOf(s.path));
      put(row.text, files.length ? `Send the formulas from the file${files.length > 1 ? 's' : ''} ${inWords(files)} to ${nameOf(d.to)}` : `Send the formulas made in ${nameOf(d.from)} to ${nameOf(d.to)}`);
      row.back.checked = backOn(d);
      row.backRow.hidden = !ownOn(d) || d.p.way === 'both' || files.length > 0 || !S.formulas.live(d.to);
      put(row.backText, `Change them in ${nameOf(d.to)} too`);
      put(row.says, ownSays(d));
      return row.node;
    }
    const node = el('div', {}, el('div', { class: 'conn-link-head conn-top' }, name, badge, shut), el('div', { class: 'conn-foot' }, toggle), box, sheet, rest);
    const put = (n, text) => { if (n.textContent !== text) n.textContent = text; };   // a status that is written again may be read out again

    return {
      node,
      focus: () => sections[0].add.focus(),
      show(p) {
        const mates = linesOf(linksOf(p.group));
        const all = whole === p.group && mates.length > 1;
        ps = all ? mates : [p];
        const mine = links(), main = mainLink(mine), on = mine.some(isUp), busy = mine.some((v) => starting.has(v.id));
        scope.node.hidden = mates.length < 2;
        scope.show([{ value: 'line', label: 'This line' }, { value: 'shape', label: 'Whole shape' }], all ? 'shape' : 'line');
        name.textContent = all ? groupName(mine) : p.name;
        badgeOf(badge, stateOf(main), busy);
        toggle.textContent = on ? 'Stop' : 'Start';
        toggle.classList.toggle('primary', !on);
        toggle.disabled = busy || mine.some((v) => v.fresh) || (!on && mine.every((v) => v.problem));
        toggle.setAttribute('aria-label', `${toggle.textContent} ${name.textContent}`);
        more.hidden = all;   // the menu is about one line

        const able = ps.filter((o) => canGo(o.a, o.b) && canGo(o.b, o.a));
        way.node.hidden = ps.every((o) => appId(o.a) === 'file' || appId(o.b) === 'file');
        if (all) {
          const both = ps.filter((o) => o.way === 'both').length;
          way.show([{ value: 'drawn', label: 'As drawn, one way' }, { value: 'both', label: 'Both ways', disabled: !able.length }], !both ? 'drawn' : both >= able.length ? 'both' : '');
          put(why, able.length < ps.length ? `Only one way: ${inWords(ps.filter((o) => !able.includes(o)).map((o) => o.name))}.` : '');
        } else {
          // Both ways between the two, so the arrow keys don't take everything off on the way there.
          way.show([{ value: 'ab', label: `${keyName(p.a)} to ${keyName(p.b)}`, disabled: !canGo(p.a, p.b) }, { value: 'both', label: 'Both ways', disabled: !able.length },
            { value: 'ba', label: `${keyName(p.b)} to ${keyName(p.a)}`, disabled: !canGo(p.b, p.a) }], p.way);
          put(why, able.length ? '' : `${keyName(canGo(p.a, p.b) ? p.b : p.a)} can't send anything back.`);
        }
        why.hidden = way.node.hidden || !why.textContent;

        const dirs = all ? [ps.flatMap((o) => o.dirs)] : p.dirs.map((d) => [d]);
        fill(box, dirs.map((d, i) => { sections[i].show(all ? 'Send files to all apps' : `Send files to ${keyName(d[0].to)}`, d, all, mine.length < 2); return sections[i].node; }));

        const could = ps.filter((o) => followers([o]).length), marked = could.filter(takesFormulas).length;
        check.disabled = !could.length;
        check.checked = marked > 0 && marked === could.length;
        check.indeterminate = marked > 0 && marked < could.length;
        put(choose, could.length ? 'Choose formulas' : 'Open formulas');
        put(says, formulaSays(ps));
        const owns = ownDirs(ps), own = owns.filter(ownOn).length;
        fill(ownBox, owns.map(ownRow));
        put(now, [all ? 'whole shape' : '', ps.some((o) => o.way === 'both') ? 'both ways' : 'one way', own ? 'formulas made in the apps' : ''].filter(Boolean).join(', '));
        const id = all ? p.group : p.id;
        if (shown !== id) { shown = id; rest.open = Boolean(prefs.lineMore || all || own); }
      },
    };
  })();
  // One link: what it does, how it goes, its sliders and what it printed.
  function makeLink(id) {
    let v = null;
    const name = el('span', {});
    const badge = el('span', { class: 'conn-badge' });
    const toggle = el('button', { type: 'button', class: 'button', onclick: () => (v.state === 'off' ? start([v]) : stop([v])) });
    const remove = el('button', { type: 'button', class: 'text-button', onclick: () => takeOff([v]) }, 'Remove');
    const head = el('div', { class: 'conn-link-head' }, name, badge, toggle, remove);
    const plan = el('p', { class: 'hint' });
    const message = el('p', { class: 'conn-message', role: 'status' });
    const sliders = el('div', { class: 'conn-controls' });
    const output = el('pre', { class: 'run-text conn-output', tabindex: '0', 'aria-label': 'What the code printed', hidden: true });
    const old = el('p', { class: 'hint', hidden: true });
    const seconds = el('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', class: 'conn-number', value: '5', 'aria-label': 'Seconds to save' });
    const motion = el('div', { class: 'conn-motion', hidden: true },
      el('button', { type: 'button', class: 'button', title: 'An animation (.glb) for Godot, Unreal, Maya or the web, and a table (.csv) for ROS 2, MATLAB or Excel', onclick: saveMotion }, 'Save motion'), seconds, 'seconds');
    const sizes = makeSizes(id);
    const node = el('div', { class: 'conn-link' }, head, plan, message, sizes.node, sliders, motion, old, output);
    const knobs = new Map();

    async function saveMotion(e) {
      const button = e.currentTarget;
      button.disabled = true;
      S.showStatus('Saving the motion…');
      try {
        const made = await invoke('conn_motion', { id, seconds: Number(seconds.value.replace(',', '.')) || 0 });
        S.showStatus(`Saved ${made.map(baseOf).join(' and ')}`);
        const folder = parentOf(made[0]);
        if (state.explorer.listings.has(folder)) loadListing(folder);
      } catch (err) { S.showStatus(errText(err), true); }
      button.disabled = false;
    }

    function showControls(controls) {
      const names = controls.map((c) => c.name).join('\n');
      if (sliders.dataset.names !== names) {
        knobs.clear();
        sliders.dataset.names = names;
        sliders.replaceChildren(...controls.map((c) => { const k = makeKnob(id, c); knobs.set(c.name, k); return k.node; }));
      }
      for (const c of controls) knobs.get(c.name).show(c);
      sliders.hidden = !controls.length;
      // An add-on from before an update doesn't send how far a number may be typed.
      old.hidden = !controls.some((c) => c.high != null && c.most == null);
      old.textContent = old.hidden ? '' : `${nameOf(v.to)} still runs an older add-on, so a number can't go past the end of its bar. Save your work in ${nameOf(v.to)}, close it, then click Open on its row in Bridges.`;
    }

    return {
      node,
      // alone: the only one on its line, so the line's own Start is enough.
      show(next, alone) {
        v = next;
        const busy = starting.has(id);
        const on = v.state !== 'off';
        name.textContent = baseOf(v.file);
        name.title = v.file;
        name.hidden = remove.hidden = !v.file;   // the parts have a checkbox instead
        head.hidden = !v.file && alone;
        badge.hidden = toggle.hidden = alone;
        remove.disabled = Boolean(v.fresh);
        remove.setAttribute('aria-label', `Remove ${name.textContent}`);
        badgeOf(badge, v.state, busy);
        plan.textContent = v.plan ? v.plan.text : '';
        plan.hidden = !v.plan;
        message.textContent = v.problem || v.message;
        message.hidden = !message.textContent;
        message.classList.toggle('is-err', Boolean(v.problem) || v.state === 'error');
        toggle.textContent = on ? 'Stop' : 'Start';
        toggle.classList.toggle('primary', !on);
        toggle.disabled = busy || v.fresh || (!on && Boolean(v.problem));
        toggle.setAttribute('aria-label', `${on ? 'Stop' : 'Start'} ${v.file ? name.textContent : 'the parts'}`);
        motion.hidden = !(v.moving && v.to === 'blender');
        sizes.show(on && !v.file && v.from === 'freecad' && v.to === 'blender');
        showControls(Array.isArray(v.controls) ? v.controls : []);
        const atEnd = output.scrollHeight - output.scrollTop - output.clientHeight < 24;
        output.hidden = !v.output.trim();
        if (output.textContent !== v.output) {
          output.textContent = v.output;
          if (atEnd) output.scrollTop = output.scrollHeight;
        }
      },
    };
  }

  // A copy from FreeCAD that got another shape in Blender: which size in
  // FreeCAD is that? Nothing changes there before the user's yes.
  function makeSizes(id) {
    const find = el('button', { type: 'button', class: 'button', onclick: look }, 'Find the size I changed');
    const says = el('p', { class: 'conn-message', role: 'status' });
    const answers = el('div', { class: 'conn-thing' });
    const node = el('div', { hidden: true }, el('div', { class: 'conn-thing' }, find), says, answers);

    function say(text, bad = false, buttons = []) {
      const inside = answers.contains(document.activeElement);
      says.textContent = text;
      says.classList.toggle('is-err', bad);
      answers.replaceChildren(...buttons.map(([label, run]) => el('button', { type: 'button', class: 'button', onclick: run }, label)));
      if (inside) find.focus();   // the button that was clicked is gone
    }
    // One at a time: a second click would ask or change twice.
    let working = false;
    async function busy(text, run) {
      if (working) return;
      working = true;
      say(text);
      try { await run(); } catch (e) { say(errText(e), true); }
      working = false;
    }
    function look() {
      return busy('Looking for the size…', async () => {
        const { part, fits } = await invoke('conn_size_find', { id });
        const now = (f) => `${f.name} = ${f.value}${f.unit ? ` ${f.unit}` : ''}`;
        const take = (f) => () => busy('Changing it in FreeCAD…', async () => {
          await invoke('conn_size_set', { id, part, size: f });
          say(`${now(f)} in FreeCAD now.`);
        });
        const leave = () => say('Nothing changed in FreeCAD.');
        if (!fits.length) say(`No size in FreeCAD gives this shape of ${part}.`);
        else if (fits.length === 1) say(`This looks like ${now(fits[0])}. Change it in FreeCAD?`, false, [['Yes', take(fits[0])], ['No', leave]]);
        else say(`${fits.length} sizes in FreeCAD give this shape. Which one do you want to change?`, false, [...fits.map((f) => [now(f), take(f)]), ['None', leave]]);
      });
    }

    return {
      node,
      show(on) {
        if (!on && !node.hidden) say('');
        node.hidden = !on;
      },
    };
  }

  // One control() of a script: a slider with its number, which can be typed too
  // (up to c.most, past the slider's end), or a checkbox for True/False.
  // The bar of a speed goes all the way to c.most.
  const barEnd = (c) => (/speed/i.test(c.name) ? c.most ?? c.high : c.high);
  const barStep = (c) => (c.whole ? 1 : (barEnd(c) - c.low) / 200 || 1);
  let knobCount = 0;
  function makeKnob(id, c) {
    const yes = typeof c.start === 'boolean';
    const field = `knob${knobCount += 1}`;
    const input = el('input', yes ? { type: 'checkbox', id: field } : { type: 'range', id: field, min: c.low, max: barEnd(c), step: barStep(c) });
    const value = yes ? el('output', { for: field })
      : el('input', { type: 'text', inputmode: 'decimal', autocomplete: 'off', class: 'conn-number', 'aria-label': `${c.name}, type a number` });
    const write = (n) => { if (yes) value.textContent = words(n); else if (document.activeElement !== value) value.value = words(n); };
    const most = () => c.most ?? c.high;   // an add-on from before sends none
    const words = (n) => (yes ? (n ? 'On' : 'Off') : c.whole ? String(n) : String(Number(Number(n).toPrecision(4))));
    let want = null, sending = false, quietUntil = 0;
    const fill = () => { if (!yes) input.style.setProperty('--at', (input.value - input.min) / (input.max - input.min) || 0); };
    async function send() {
      sending = true;
      while (want !== null) {
        const now = want;
        want = null;
        try { await invoke('conn_control', { id, name: c.name, value: now }); } catch (e) { S.showStatus(errText(e), true); }
      }
      sending = false;
      quietUntil = performance.now() + 500;
    }
    input.addEventListener('input', () => {
      want = yes ? input.checked : Number(input.value);
      write(want);
      fill();
      if (!sending) send();
    });
    if (!yes) {
      let before = '', entered = false;   // entered: Enter was just pressed in it
      const leave = () => { value.value = before; value.blur(); };
      const take = () => {
        const text = value.value.trim().replace(',', '.');
        if (text === before) return;
        const n = text === '' ? NaN : Number(text);
        if (!Number.isFinite(n)) { value.value = before; S.showStatus(`${c.name} takes a number`, true); return; }
        want = Math.min(Math.max(c.whole ? Math.round(n) : n, c.low), most());
        if (n < c.low || n > most()) S.showStatus(`${c.name} goes from ${words(c.low)} to ${words(most())}`, true);
        before = value.value = words(want);
        c = { ...c, value: want };
        input.value = want;   // stays at its end for more than that
        fill();
        if (!sending) send();
      };
      value.addEventListener('focus', () => { before = value.value; value.select(); value.title = `Type a number from ${words(c.low)} to ${words(most())}`; });
      // The first click selects the whole number, so typing replaces it. By itself
      // it would set the cursor somewhere in it. The same for a click after Enter:
      // a 2 typed behind a 10 made 102.
      value.addEventListener('mousedown', (e) => {
        if (document.activeElement === value && !entered) return;
        e.preventDefault();
        value.focus();
        value.select();
        entered = false;
      });
      value.addEventListener('blur', take);
      value.addEventListener('keydown', (e) => {
        entered = e.key === 'Enter';
        if (entered) { e.preventDefault(); take(); value.select(); }
        else if (e.key === 'Escape') { e.stopPropagation(); leave(); }
      });
    }
    return {
      node: el('div', { class: 'conn-knob' }, el('label', { for: field }, c.name), input, value),
      show(now) {
        // Not while the user moves it: the answer is a moment behind.
        if (sending || performance.now() < quietUntil) return;
        c = now;
        if (yes) input.checked = Boolean(c.value);
        else {
          input.min = c.low; input.max = barEnd(c); input.step = barStep(c);
          input.value = c.value;
          fill();
        }
        write(c.value);
      },
    };
  }

  /*── The picture: what the user did with it ──*/
  const linksOf = (group) => views.filter((v) => groupOf(v) === group);
  const toSave = (v) => ({ id: v.fresh ? '' : v.id, from: v.from, to: v.to, file: v.file, unit: v.unit, up: v.up, all: v.all });
  const MODELS = ['blender', 'freecad'];   // apps that send their parts live
  const EXACT = ['solidworks', 'fusion360'];   // apps that get FreeCAD's parts as a STEP file
  const partsGo = (from, to) => MODELS.includes(from) && (MODELS.includes(to) || (from === 'freecad' && EXACT.includes(to)));
  const appId = (key) => (key.startsWith('file:') ? 'file' : key);

  // What could go from one app to another: what was cut there, a file the app
  // already works on, its parts, or the file it has open.
  async function ways(from, to) {
    const id = appId(from);
    if (from === to || appId(to) === 'file') return [];
    const list = [];
    const add = (file, unit = 'mm', all = false, up = '') => { if (!list.some((c) => c.file === file)) list.push({ id: '', from: id, to, file, unit, up, all }); };
    if (id === 'file') { add(from.slice(5)); return list; }
    for (const v of cutOff.get(`${from}>${to}`) || []) add(v.file, v.unit, v.all, v.up);
    for (const v of views) if (v.from === id && v.file) add(v.file);
    if (partsGo(id, to)) add('', 'mm', true);
    if (tool(id)?.live) {
      const open = await invoke('conn_open_file', { tool_id: id }).catch(() => null);
      if (open) add(open);
    }
    return list;
  }
  const isThere = (c) => views.find((v) => v.from === c.from && v.to === c.to && v.file === c.file);
  // An app would read its own save again. Parts are no file: the core sees to those.
  const comesBack = (c, links = views) => Boolean(c.file) && links.some((v) => v.from === c.to && v.to === c.from && v.file === c.file);
  const checked = (c) => invoke('conn_check', { connection: c }).then((plan) => ({ link: c, plan }), (e) => ({ why: errText(e) }));

  // The first way that works, in the direction it was drawn or the other one.
  async function findWay(a, b) {
    const both = await Promise.all([ways(a, b), ways(b, a)]);
    const list = both.flat().filter((c) => !comesBack(c));
    const found = await Promise.all(list.map((c) => (isThere(c) ? { there: isThere(c) } : checked(c).then((x) => (x.plan?.needs_unit ? { ask: c } : x)))));
    return found.find((x) => x.link) || found.find((x) => x.there) || found.find((x) => x.ask) || found.find((x) => x.why) || {};
  }

  // The mouse is over an app: look already, so letting go is instant.
  const aims = new Map();
  const aimed = (key, look) => {
    const hit = aims.get(key);
    if (hit && performance.now() - hit.at < 3000) return hit.answer;
    const answer = look();
    aims.set(key, { answer, at: performance.now() });
    return answer;
  };
  const aim = (a, b) => aimed(`${a.key}>${b.key}`, () => findWay(a.key, b.key));

  let freshCount = 0;
  const freshLink = ({ link, plan }) => ({ ...link, ...OFF, id: `fresh${freshCount += 1}`, fresh: true, plan, problem: null });

  // Change the links of a shape, or of two that become one: at once in the
  // picture, and with one save. `make` gets the links as they are now.
  async function saveLinks(old, make, done = '') {
    const refuse = (why) => { S.showStatus(why, true); render(); return false; };
    if (old.some((v) => v.fresh)) return refuse('The last change is still being saved. Try again');
    const group = old.length ? groupOf(old[0]) : `new${freshCount += 1}`;
    const next = make(old).map((v) => ({ ...v, group }));
    if (next.length > MOST) return refuse(`One connection can pass ${MOST} things at most. Remove something first`);
    // The core finds the shape by the links it has already.
    if (old.length && next.every((v) => v.fresh)) next[0] = { ...next[0], id: old[0].id, fresh: false };
    // In its place, so the shapes don't jump around.
    const list = views.filter((v) => !old.includes(v));
    const at = views.findIndex((v) => old.includes(v));
    list.splice(at < 0 ? list.length : at, 0, ...next);
    try {
      await change(list, async () => {
        const saved = await invoke('conn_save', { connections: next.map(toSave) });
        // Their real names at once: the list may have to wait until a drag ends.
        views = views.map((v) => { const c = saved[next.findIndex((x) => x.id === v.id)]; return c ? { ...v, id: c.id, group: c.group, fresh: false } : v; });
      });
      if (done) S.showStatus(done);
      return true;
    } catch (e) { S.showStatus(errText(e), true); return false; }
  }

  // What went that way before it was taken away, else the parts if both apps can.
  async function bringBack(from, to, links) {
    const same = (c) => (v) => v.from === c.from && v.to === c.to && v.file === c.file;
    let list = (cutOff.get(`${from}>${to}`) || [])
      .map((v) => ({ ...toSave(v), id: '' }))
      .filter((c) => !links.some(same(c)) && !comesBack(c, links));
    if (!list.length && partsGo(from, to)) list = [{ id: '', from, to, file: '', unit: 'mm', up: '', all: true }];
    return (await Promise.all(list.map(checked))).filter((x) => x.link).map(freshLink);
  }

  async function connect(a, b) {
    if (a.key === b.key) return;
    const near = () => [...new Set([a.group, b.group])].filter(Boolean).flatMap(linksOf);
    const line = linesOf(near()).find((p) => p.two === pairKey(a.key, b.key));
    if (line && a.group && b.group && a.group !== b.group) { saveLinks(near(), (old) => old); return; }   // linked in one of the two shapes: they become one
    const isLinked = (id) => {
      pick(id);
      S.showStatus(`${keyName(a.key)} and ${keyName(b.key)} are connected already. Beside the picture you choose what goes along`);
    };
    if (line) { isLinked(line.id); return; }
    const found = await aim(a, b);
    aims.clear();
    if (found.there && !found.link) { isLinked(lineId(found.there)); return; }
    if (!found.link) {
      const source = [a.key, b.key].find((k) => appId(k) !== 'file') || a.key;
      const [from, to] = targets.includes(b.key) ? [a.key, b.key] : targets.includes(a.key) ? [b.key, a.key] : [];
      if (!to) { S.showStatus(found.why || `${nameOf(source)} can't take part in a connection yet`, true); return; }
      openForm([], near(), found.ask || { from: appId(from), to, file: from.startsWith('file:') ? from.slice(5) : '', unit: 'mm', all: false });
      return;
    }
    const link = freshLink(found);
    const way = `${keyOf(link)}>${link.to}`;
    const rest = cutOff.has(way) ? await bringBack(keyOf(link), link.to, [link]) : [];
    picked = `|${pairKey(a.key, b.key)}`;
    whole = null;
    if (await saveLinks(near(), (old) => [...old, link, ...rest.filter((v) => cutOff.get(way).some((o) => o.file === v.file))])) cutOff.delete(way);
  }

  // One end of a line was put on another app: everything on it goes along.
  const aimLine = (id, end, app) => aimed(`${id}${end}>${app.key}`, async () => {
    const p = linesOf(views).find((x) => x.id === id);
    if (!p) return { why: "This connection isn't there any more" };
    const [gone, stays] = end === 'a' ? [p.a, p.b] : [p.b, p.a];
    const both = linesOf([...linksOf(p.group), ...linksOf(app.group)]);
    if (stays === app.key || both.some((o) => o.two === pairKey(stays, app.key))) {
      return { why: 'These apps are connected already' };
    }
    if (app.key.startsWith('file:')) {
      if (p.way === 'both' || p.links[0].to === gone) return { why: "A file can't take anything" };
      if (p.links.length > 1) return { why: `This line passes ${p.links.length} things, so its end can't be one file` };
    }
    const moved = await Promise.all(p.links.map((v) => {
      const c = toSave(v);
      return checked(v.to === gone ? { ...c, to: app.key } : app.key.startsWith('file:') ? { ...c, from: 'file', file: app.key.slice(5) } : { ...c, from: app.key });
    }));
    return moved.find((x) => x.why) || { moved };
  });
  async function moveLine(id, end, app) {
    const p = linesOf(views).find((x) => x.id === id);
    if (!p || (end === 'b' ? p.b : p.a) === app.key) return;
    const found = await aimLine(id, end, app);
    aims.clear();
    if (!found.moved) { S.showStatus(found.why, true); return; }
    keep(p.links);
    const now = end === 'a' ? { a: app.key, b: p.b } : { a: p.a, b: app.key };
    const two = pairKey(now.a, now.b);
    seats.set(two, [now.a, now.b]);
    const formulas = takesFormulas(p), both = chosenBoth(p);
    if (formulas) noteFormulas([now], true);
    if (both) noteWay(now, true);
    picked = `|${two}`;
    whole = null;
    const mates = [...new Set([p.group, app.group])].filter(Boolean).flatMap(linksOf);
    const done = await saveLinks(mates, (old) => old.map((v) => {
      const x = found.moved.find((m) => m.link.id === v.id);
      return x ? { ...v, ...x.link, ...OFF, plan: x.plan, problem: null } : v;
    }));
    if (!done) return;
    if (formulas) noteFormulas([p], false);
    if (both) noteWay(p, false);
  }

  // The apps of a cut line stay beside the shapes, ready to be connected again.
  function keep(links) {
    for (const v of links) for (const id of [v.from, v.to]) if (id !== 'file' && !extra.includes(id)) extra.push(id);
    remember(links);
  }
  function remember(links) {
    const ways = new Map();
    for (const v of links) ways.set(`${keyOf(v)}>${v.to}`, [...(ways.get(`${keyOf(v)}>${v.to}`) || []), v]);
    for (const [way, list] of ways) cutOff.set(way, list);
  }
  async function cutShape(group) {
    const links = linksOf(group);
    keep(links);
    try {
      const cut = () => change(views.filter((v) => groupOf(v) !== group), () => invoke('conn_delete', { id: group }));
      await cut();
      S.showStatus('Connection cut');
      S.did('cutting a connection', async () => {
        const saved = await change(views, () => invoke('conn_save', { connections: links.map((v) => ({ ...toSave(v), id: '' })) }));
        group = groupOf(saved[0]);
      }, cut);
    } catch (e) { S.showStatus(errText(e), true); }
  }
  async function cutLine(p) {
    const mine = linksOf(p.group).filter((v) => lineId(v) === p.id);
    if (mine.length === linksOf(p.group).length) await cutShape(p.group);
    else {
      keep(mine);
      const rest = new Set(linksOf(p.group).filter((v) => !mine.includes(v)).map((v) => v.id));
      const cut = (old) => old.filter((v) => lineId(v) !== p.id);
      if (!await saveLinks(linksOf(p.group), cut)) return;
      // The shape may have another name by then: the links that stayed tell which it is.
      const again = async (make) => {
        const one = views.find((v) => rest.has(v.id));
        if (!one || !await saveLinks(linksOf(groupOf(one)), make)) throw new Error('The connection has changed since');
      };
      S.did('cutting a connection', () => again((old) => [...old, ...mine.map((v) => freshLink({ link: v, plan: v.plan }))]), () => again(cut));
    }
    S.showStatus(`Cut. Draw a line from ${keyName(p.dirs[0].from)} to ${keyName(p.dirs[0].to)} to connect them again`);
  }

  function lineMenu(id, x, y, back) {
    const p = linesOf(views).find((o) => o.id === id);
    if (!p) return;
    pick(id);
    if (p.links.some((v) => v.fresh)) return;
    const mates = linksOf(p.group), several = linesOf(mates).length > 1;
    const [d] = p.dirs, shown = p.links.find((v) => v.from === 'vscode' && v.file);
    const passesParts = linksIn(d).some((v) => !v.file);
    const startStop = p.links.some(isUp)
      ? { label: 'Stop', mark: '■', run: () => stop(p.links) }
      : {
        label: 'Start',
        mark: '▶',
        disabled: p.links.every((v) => v.problem || starting.has(v.id)),
        run: () => start(p.links),
      };
    let wayItem = null;
    if (p.way === 'both') {
      wayItem = { label: 'One way', mark: '→', run: () => setWay([p], 'drawn') };
    } else if (canGo(d.to, d.from)) {
      wayItem = { label: 'Both ways', mark: '⇄', run: () => setWay([p], 'both') };
    }
    popup(p.name, x + 6, y + 6, [
      startStop,
      wayItem,
      'sep',
      sendsParts(d) ? { label: 'Parts', mark: passesParts ? '✓' : '', run: () => setParts([d], !passesParts) } : null,
      { label: 'Formulas…', mark: takesFormulas(p) ? '✓' : '', run: () => chooseFormulas([p.id]) },
      { label: 'Add a file…', run: () => addFile([d]) },
      'sep',
      { label: 'Cut this connection', mark: '✂', run: () => cutLine(p) },
      // The dialog has one app the work comes from. The parts first: a file of its own is told apart from them.
      {
        label: 'Edit…',
        run: () => {
          const mine = linksIn(d).sort((v, o) => Boolean(v.file) - Boolean(o.file));
          openForm(mine, linksOf(p.group).filter((o) => !mine.includes(o)));
        },
      },
      shown ? { label: 'Show the file in VS Code', run: () => invoke('conn_show', { id: shown.id }).catch((e) => S.showStatus(errText(e), true)) } : null,
      ...(several ? ['sep',
        { label: 'What the whole shape passes', run: () => { pick(id, true); panel.focus(); } },
        mates.every(isUp) ? null : { label: 'Start the whole shape', run: () => start(linksOf(p.group)) },
        mates.some(isUp) ? { label: 'Stop the whole shape', run: () => stop(linksOf(p.group)) } : null,
        map.isPlaced(p.group) ? { label: 'Tidy up the shape', run: () => map.tidy(p.group) } : null,
        { label: 'Cut the whole shape', danger: true, note: `${linesOf(mates).length} lines`, run: () => cutShape(p.group) }] : []),
    ], back || map.lineNode(id), Boolean(back));
  }

  // The same with the keyboard: an app's menu lists what it can go to.
  function appMenu(app, node) {
    // Already joined to this app inside the same shape: a second line there would do nothing.
    const joined = (other) => Boolean(app.group) && other.dataset.group === app.group
      && views.some((v) => groupOf(v) === app.group
        && [keyOf(v), v.to].includes(app.key)
        && [keyOf(v), v.to].includes(other.dataset.app));
    const others = [...document.querySelectorAll('#connMap .map-app:not(.map-more)')]
      .filter((n) => n.dataset.app !== app.key && !joined(n));
    const seen = new Set();
    const t = tool(app.key);
    const r = node.getBoundingClientRect();
    popup(app.key, r.right - 12, r.top + 6, [
      ...others.filter((n) => !seen.has(n.dataset.app) && seen.add(n.dataset.app)).slice(0, 8).map((n) => ({
        label: `Connect to ${n.querySelector('.map-name').textContent}`, mark: '+', run: () => connect(app, { key: n.dataset.app, group: n.dataset.group }),
      })),
      t && t.opens ? {
        label: `Open ${t.name}`,
        run: async () => {
          if (!tool(t.id).connected) await toggleConnection(tool(t.id));
          openTool(tool(t.id));
        },
      } : null,
      map.isPlaced(app.group, app.key) ? { label: app.group ? 'Tidy up the shape' : 'Put it back in line', run: () => map.tidy(app.group) } : null,
      !app.group && extra.includes(app.key) && !(t && t.connected) ? {
        label: 'Take away',
        run: () => {
          extra.splice(extra.indexOf(app.key), 1);
          render();
        },
      } : null,
      !others.length && !(t && t.opens) ? { label: 'Add an app first', disabled: true, run() {} } : null,
    ], node);
  }

  function moreMenu(node) {
    const r = node.getBoundingClientRect();
    const shown = new Set([...document.querySelectorAll('#connMap .map-app')].map((n) => n.dataset.app));
    const usable = state.tools.filter((t) => !shown.has(t.id) && !isMissing(t) && (targets.includes(t.id) || t.id === 'vscode'));
    popup('Add an app', r.right - 12, r.top + 6, [
      ...usable.map((t) => ({ label: t.name, mark: '+', run: () => {
        extra.push(t.id);
        render();
        document.querySelector(`#connMap .map-app[data-app="${t.id}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      } })),
      usable.length ? 'sep' : null,
      { label: 'Choose an app and a file…', run: () => openForm() },
    ], node);
  }

  const map = S.makeMap($('connMap'), {
    idle: () => { if (again) load(); },
    connect, moveLine, aim, aimLine, open: pick, line: lineMenu, app: appMenu, more: moreMenu,
    toggle: (group) => { const links = linksOf(group); if (links.some(isUp)) stop(links); else start(links); },
  });

  /*── Start and stop ──*/
  // The user's click on Start: connect the apps and begin, then open them. A
  // link that can't start doesn't hold up the others.
  async function start(links) {
    links = links.filter((v) => v.state === 'off' && !v.problem && !v.fresh && !starting.has(v.id));
    if (!links.length) return;
    for (const v of links) { starting.add(v.id); sent.delete(v.from); sent.delete(v.to); }
    S.setPanelTab('connections');
    render();
    const failed = [];
    const appsOf = (v) => [v.from, v.to].map(tool).filter((t, i, all) => t && all.indexOf(t) === i);
    const neededBy = (v) => appsOf(v).filter((t) => t.link === 'live' && (t.id === v.to || !v.file));
    for (const id of new Set(links.flatMap((v) => appsOf(v).filter((t) => t.opens || neededBy(v).includes(t)).map((t) => t.id)))) {
      if (!tool(id).connected && !isMissing(tool(id))) await toggleConnection(tool(id));
    }
    const begun = [];
    await Promise.all(links.map(async (v) => {
      try {
        const lacking = neededBy(v).find((t) => isMissing(t));
        if (lacking) throw new Error(`${lacking.name} isn't on this computer. Install it, then click Scan again in Bridges`);
        await invoke('conn_start', { id: v.id });
        begun.push(v);
      } catch (e) { failed.push(`${linkName(v)}: ${errText(e)}`); }
      starting.delete(v.id);
    }));
    load();
    // Each app once, also when several links use it. VS Code opens with the files.
    const shown = links.filter((v) => begun.includes(v) && v.from === 'vscode' && v.file);
    await Promise.all([...new Set(begun.flatMap(appsOf).map((t) => t.id))].map(async (id) => {
      const now = tool(id);
      if (!now.opens || isMissing(now) || !now.connected) return;
      const files = now.id === 'vscode' ? shown.filter((v, i) => shown.findIndex((o) => o.file === v.file) === i).reverse() : [];
      try {
        if (isInside(now) || !files.length) await openTool(now);
        // The main file last, so it is the one in front.
        for (const v of files) {
          await invoke('conn_show', { id: v.id });
          if (v !== files[files.length - 1]) await new Promise((r) => setTimeout(r, 1000));
        }
      } catch (e) { failed.push(`${now.name}: ${errText(e)}`); }
    }));
    if (failed.length) S.showStatus(`Couldn't start everything. ${failed.join('. ')}`, true);
  }

  async function stop(links) {
    links = views.filter((v) => isUp(v) && links.some((o) => o.id === v.id));
    try {
      await change(views.map((v) => (links.includes(v) ? { ...v, ...OFF } : v)),
        () => Promise.all(links.map((v) => invoke('conn_stop', { id: v.id }))));
    } catch (e) { S.showStatus(errText(e), true); }
  }

  async function stopAll() {
    try {
      await change(views.map((v) => ({ ...v, ...OFF })), () => invoke('conn_stop_all'));
    } catch (e) { S.showStatus(errText(e), true); }
  }

  /*── Setting one up ──*/
  const form = { dialog: $('connDialog'), from: $('connFrom'), place: $('connFromPlace'), file: $('connFile'), rows: $('connRows') };
  const MOST = 12;       // the same as in connect.rs
  let editing = [];      // the links being changed, none for a new connection
  let others = [];       // the other links of their shape: they stay as they are
  let rows = [];         // one for each app it goes to
  let checks = 0;
  let rowCount = 0;

  function options(select, ids, first) {
    const group = (label, tools) => (tools.length ? el('optgroup', { label }, tools.map((t) => el('option', { value: t.id }, t.name))) : null);
    const tools = ids.map(tool).filter(Boolean);
    select.replaceChildren(...[first, group('On this computer', tools.filter((t) => !isMissing(t))), group('Not installed', tools.filter(isMissing))].filter(Boolean));
  }
  const here = (id) => Boolean(tool(id)) && !isMissing(tool(id));

  // Where an app is used: the same choice as on its row in Bridges. Inside is
  // offered first for an app that isn't connected yet.
  function showPlace(place, id) {
    const t = tool(id);
    place.parentElement.hidden = !(t && t.opens);
    place.value = t && t.connected && !isInside(t) ? 'outside' : 'inside';
  }

  // One app the connection goes to. `gets` is what reaches it: "main" (the
  // same as the first app), "own" (a file of its own) or "from:blender" (the
  // parts another app of this connection shows).
  function makeRow(to, link) {
    const n = rowCount += 1;
    const field = (label, control, cls = '') => el('div', { class: `field-row ${cls}` }, el('label', { for: control.id }, label), control);
    const row = {
      id: link ? link.id : '', kind: '', plan: null,
      app: el('select', { id: `connTo${n}` }),
      place: el('select', { id: `connPlace${n}` }, el('option', { value: 'inside' }, 'Inside Taricha'), el('option', { value: 'outside' }, 'In its own window')),
      gets: el('select', { id: `connGets${n}` }),
      file: el('input', { id: `connOwn${n}`, type: 'text', spellcheck: 'false', autocomplete: 'off' }),
      unit: el('select', { id: `connUnit${n}` }, [['mm', 'Millimetres'], ['cm', 'Centimetres'], ['m', 'Metres'], ['inch', 'Inches'], ['foot', 'Feet']].map(([value, text]) => el('option', { value }, text))),
      up: el('select', { id: `connUp${n}` }, [['', 'As usual for this kind of file'], ['z', 'Z (Blender, FreeCAD, 3D printing)'], ['y', 'Y (Maya, Godot, games)']].map(([value, text]) => el('option', { value }, text))),
      all: el('input', { type: 'checkbox' }),
      says: el('p', { class: 'conn-plan', role: 'status' }),
    };
    options(row.app, targets);
    row.app.value = to;
    row.unit.value = (link && link.unit) || 'mm';
    row.up.value = (link && link.up) || '';
    row.all.checked = Boolean(link && link.all);
    row.remove = el('button', { type: 'button', class: 'icon-button', title: 'Remove', onclick: () => {
      const at = rows.indexOf(row);
      rows.splice(at, 1);
      row.node.remove();
      rows[Math.min(at, rows.length - 1)].app.focus();
      check();
    } }, '×');
    row.getsRow = field('Gets', row.gets);
    row.fileRow = field('Its file', row.file);
    row.unitRow = field("Unit of the file (it doesn't say)", row.unit);
    row.upRow = field('Which way is up', row.up);
    row.allRow = el('label', { class: 'conn-check' }, row.all, ' Follow every visible part, not only the selected ones');
    row.example = el('button', { type: 'button', class: 'text-button', onclick: () => example(row) }, 'Make an example: a robot arm');
    row.node = el('div', { class: 'conn-row', role: 'group' },
      el('div', { class: 'conn-pair' }, field('Runs or shows in', row.app), field('Use it', row.place, 'conn-place'), row.remove),
      row.getsRow, row.fileRow, el('div', { class: 'conn-links' }, row.example), row.unitRow, row.upRow, row.allRow, row.says);
    row.app.addEventListener('change', () => { formError(''); showPlace(row.place, row.app.value); check(); });
    row.gets.addEventListener('change', () => { row.want = row.gets.value; check(); if (row.want === 'own') row.file.focus(); });
    row.unit.addEventListener('change', check);
    row.up.addEventListener('change', check);
    row.file.addEventListener('input', checkSoon);
    showPlace(row.place, to);
    rows.push(row);
    form.rows.append(row.node);
    return row;
  }

  // `first`: what to fill in for a new one.
  async function openForm(links, mates, first) {
    editing = links || [];
    others = mates || [];
    try {
      if (!targets.length) targets = await invoke('conn_targets');
    } catch (e) { S.showStatus(errText(e), true); return; }
    options(form.from, state.tools.map((t) => t.id), el('option', { value: 'file' }, 'Any other program (choose a file)'));
    const picked = state.explorer.selected && !state.explorer.selected.is_dir ? state.explorer.selected.path : '';
    const main = editing[0] || first;
    form.from.value = main ? main.from : here('vscode') ? 'vscode' : 'file';
    form.file.value = main ? main.file : picked;
    showPlace(form.place, form.from.value);
    rows = [];
    form.rows.replaceChildren();
    for (const v of editing.length ? editing : first ? [first] : []) {
      const row = makeRow(v.to, v);
      const same = v.from === main.from && v.file === main.file;
      row.want = same ? 'main' : v.file ? 'own' : `from:${v.from}`;
      if (row.want === 'own') row.file.value = v.file;
    }
    if (!main) makeRow(['blender', 'freecad', 'python'].find((id) => here(id) && targets.includes(id)) || targets[0]);
    $('connTitle').textContent = editing.length ? 'Change connection' : 'New connection';
    formError('');
    form.dialog.showModal();
    form.from.focus();
    if (!main && !form.file.value) await fromApp(true);
    check();
  }

  $('connAdd').addEventListener('click', async () => {
    const used = rows.map((r) => r.app.value);
    const free = targets.filter((id) => !used.includes(id) && id !== form.from.value);
    // Offer one that is here and can use the file, if there is one.
    const file = form.file.value.trim();
    const near = free.filter(here).sort((a, b) => MODELS.includes(b) - MODELS.includes(a));
    const able = await Promise.all(near.map((id) => invoke('conn_check', { connection: { from: form.from.value, to: id, file } }).then(() => true, () => false)));
    if (rows.length >= MOST) return;
    const row = makeRow(near[able.indexOf(true)] || near[0] || free[0] || targets[0]);
    // A script is written for one app, so another one gets what it makes.
    const maker = MODELS.includes(row.app.value) && rows.find((r) => r.kind === 'code' && MODELS.includes(r.app.value));
    if (maker) row.want = `from:${maker.app.value}`;
    row.app.focus();
    row.node.scrollIntoView({ block: 'nearest' });
    check();
  });

  // What a row can get, given the others. An app shows parts to pass on when
  // the connection's code makes them there.
  function showGets(row) {
    const others = rows.filter((r) => r !== row && r.app.value !== row.app.value && MODELS.includes(r.app.value) && (r.kind === 'code' || row.want === `from:${r.app.value}`));
    const from = MODELS.includes(row.app.value) ? [...new Set(others.map((r) => r.app.value))].filter((id) => id !== form.from.value) : [];
    const main = form.file.value.trim() ? `The same file (${baseOf(form.file.value.trim())})` : `The same as above`;
    const list = [['main', main], ...from.map((id) => [`from:${id}`, `The parts shown in ${nameOf(id)}`]), ['own', 'A file of its own']];
    const key = JSON.stringify(list);
    if (row.gets.dataset.key !== key) {
      row.gets.dataset.key = key;
      row.gets.replaceChildren(...list.map(([value, text]) => el('option', { value }, text)));
    }
    row.gets.value = list.some(([value]) => value === row.want) ? row.want : 'main';
  }

  function linkOf(row) {
    const gets = row.gets.value;
    const base = { id: row.id, to: row.app.value, unit: row.unit.value, up: row.up.value };
    if (gets.startsWith('from:')) return { ...base, from: gets.slice(5), file: '', all: true };
    return { ...base, from: form.from.value, file: (gets === 'own' ? row.file : form.file).value.trim(), all: row.all.checked };
  }

  async function savePlaces() {
    const wanted = new Map(rows.map((r) => [r.app.value, r.place.value]));
    wanted.set(form.from.value, form.place.value);
    for (const [id, place] of wanted) {
      const t = tool(id);
      if (t && t.opens && t.display_mode !== place) await setToolMode(id, place);
    }
  }

  // Say what the choice will do, before anything is saved.
  async function check() {
    const mine = checks += 1;
    const from = form.from.value;
    $('connFileUse').hidden = !(tool(from) && tool(from).live && tool(from).connected);
    $('connFileHint').textContent = MODELS.includes(from)
      ? `Leave it empty to follow the parts in ${nameOf(from)} themselves.`
      : 'The file you save while you work. Pick one in the Explorer first to have it filled in.';
    $('connAdd').disabled = rows.length >= MOST;
    rows.forEach(showGets);
    const results = await Promise.all(rows.map(async (row) => {
      const link = linkOf(row);
      try { return { link, plan: await invoke('conn_check', { connection: link }) }; } catch (e) { return { link, why: errText(e) }; }
    }));
    if (mine !== checks) return;
    const seen = new Set();
    let good = true;
    results.forEach(({ link, plan, why }, i) => {
      const row = rows[i];
      const key = [link.from, link.to, link.file].join('\n');
      if (seen.has(key)) { plan = null; why = `${nameOf(link.to)} already gets this. Choose another app, or give it a file of its own.`; }
      if (comesBack(link, others)) { plan = null; why = `${baseOf(link.file)} already goes to ${nameOf(link.from)}. Choose another one.`; }
      seen.add(key);
      row.kind = plan ? plan.kind : '';
      row.says.textContent = plan ? plan.text : why;
      row.says.classList.toggle('is-bad', !plan);
      const several = rows.length > 1;
      row.node.setAttribute('aria-label', nameOf(link.to));
      row.remove.hidden = !several;
      row.remove.setAttribute('aria-label', `Remove ${nameOf(link.to)}`);
      row.getsRow.hidden = !several && row.gets.value === 'main';
      row.fileRow.hidden = row.gets.value !== 'own';
      row.example.hidden = !MODELS.includes(link.to) || row.gets.value.startsWith('from:');
      row.unitRow.hidden = row.upRow.hidden = !(plan && plan.needs_unit);
      row.allRow.hidden = !(plan && plan.kind === 'model') || row.gets.value.startsWith('from:');
      if (!plan) good = false;
    });
    // Knowing what each app does may add a choice for the others.
    rows.forEach(showGets);
    $('connStart').disabled = $('connSave').disabled = !good;
  }

  async function fromApp(quiet) {
    const id = form.from.value;
    if (id === 'file') return;
    const path = await invoke('conn_open_file', { tool_id: id }).catch(() => null);
    if (path && !(quiet && form.file.value)) form.file.value = path;   // not over what was typed meanwhile
    else if (!path && !quiet) formError(`${nameOf(id)} has no saved file open.`);
  }

  // The example is made for one app: the connection's file when it has none
  // yet, else a file of that app's own.
  async function example(row) {
    formError('');
    try {
      const folder = state.explorer.root || await invoke('home_dir');
      const path = await invoke('conn_example', { tool_id: row.app.value, folder });
      if (!form.file.value.trim() || rows.length === 1) { form.file.value = path; row.want = 'main'; } else { row.file.value = path; row.want = 'own'; }
      if (state.explorer.listings.has(folder)) loadListing(folder);
    } catch (e) { formError(errText(e)); }
    check();
  }

  function formError(text) {
    $('connFormError').textContent = text;
    $('connFormError').hidden = !text;
  }

  async function save(andStart) {
    formError('');
    try {
      // In their order, so the shape stays as it is.
      const mine = rows.map(linkOf);
      const group = others.length || editing.length ? groupOf((editing[0] || others[0])) : '';
      const all = views.filter((v) => others.includes(v) || others.some((o) => o.id === v.id) || (group && groupOf(v) === group && editing.some((o) => o.id === v.id)))
        .map((v) => (editing.some((o) => o.id === v.id) ? mine.find((c) => c.id === v.id) : toSave(v))).filter(Boolean);
      const saved = await invoke('conn_save', { connections: [...all, ...mine.filter((c) => !all.includes(c))] });
      await savePlaces();
      form.dialog.close();
      S.setPanelTab('connections');
      await load();
      const own = saved.filter((c) => !others.some((o) => o.id === c.id)).map((c) => c.id);
      if (own.length) pickLink(own[0]);
      if (andStart) start(views.filter((v) => own.includes(v.id)));
    } catch (e) { formError(errText(e)); }
  }

  let typing = 0;
  function checkSoon() { clearTimeout(typing); typing = setTimeout(check, 250); }
  form.file.addEventListener('input', checkSoon);
  form.from.addEventListener('change', () => { formError(''); showPlace(form.place, form.from.value); check(); });
  $('connFileUse').addEventListener('click', async () => { formError(''); await fromApp(false); check(); });
  $('connForm').addEventListener('submit', (e) => { e.preventDefault(); if (!$('connStart').disabled) save(true); });
  $('connSave').addEventListener('click', () => save(false));
  $('connCancel').addEventListener('click', () => form.dialog.close());
  $('connNew').addEventListener('click', () => openForm());
  $('connEmptyNew').addEventListener('click', () => openForm());

  let soon = 0;
  let more = false;
  tauriEvent('connections-changed', () => {
    // At once, but a running script reports often: at most ten times a second.
    if (soon) { more = true; return; }
    const draw = () => { more = false; load(); soon = setTimeout(() => { soon = 0; if (more) draw(); }, 100); };
    draw();
  });

  // An app that is connected or found in Bridges joins the picture.
  S.drawConnections = () => { if (shown()) { askFormulas(); render(); } else follow(); };
  document.addEventListener('studio:panel-tab', (e) => {
    S.drawConnections();   // what changed while it was hidden
    if (e.detail !== 'connections' || !leftFor) return;
    // Back from the formulas: the line the user came from.
    pick(leftFor.id, leftFor.all);
    leftFor = null;
    map.lineNode(picked)?.focus();
  });

  S.connections = {
    open: () => openForm(),
    stopAll,
    // For the menu: each connection with a check mark while it runs.
    items: () => [...groups().values()].map((links) => {
      const on = links.some((v) => v.state !== 'off');
      return {
        label: links.length > 1 ? groupName(links) : linkName(links[0]),
        checked: on,
        run: () => (on ? stop(links) : start(links)),
      };
    }),
    running: () => views.some((v) => v.state !== 'off'),
    // Whether a connection works with this file, or with one in this folder.
    uses: (path) => views.some((v) => v.file === path || (v.file || '').startsWith(`${path}/`) || (v.file || '').startsWith(`${path}\\`)),
  };
  invoke('conn_targets').then((ids) => { targets = ids; render(); }).catch(() => {});
  load();
})();
