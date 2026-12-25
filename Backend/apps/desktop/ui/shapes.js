// Taricha — the picture of the connections: every app is a
// point, a line stands between two of them for everything that goes along
// there, with an arrow at each end that gets something. Two apps make a line, three a triangle, and so on;
// separate connections stand side by side until the user moves them. Drag an
// app to move it, or the space between the apps of a shape to move all of it,
// or the empty space to slide the picture;
// drag from the + on an app to another app to connect them (dropping an app
// on another one does the same); drag a line to put its nearest end on
// another app; click a line for its panel, right-click it or click an app for a menu. This file only draws and
// says what the user did (`on`); connect.js decides what that means. Uses
// helpers from state.js and views.js.
//
// Smooth: the webview draws without the graphics card (see main.rs), so a drag
// changes only what moves, once per frame, measures nothing on the page, and
// `studio.dragging` keeps the live pictures of the apps still meanwhile.

window.studio.makeMap = function makeMap(root, on) {
  const S = window.studio;
  const NS = 'http://www.w3.org/2000/svg';
  const draw = (tag, attrs) => {
    const n = document.createElementNS(NS, tag);
    for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
    return n;
  };
  const HALF = 41, UP = 20, DOWN = 38;   // what an app takes up around its middle
  const RIM = 24;                        // from an app's middle to where its lines begin
  const SPACE = 22;                      // between shapes
  const LOOSE = '';                      // the "group" of apps without a connection
  const MORE = '+';                      // the Add app button, placed like an app
  const calm = window.matchMedia('(prefers-reduced-motion: reduce)');

  const icons = new Map();    // app -> its picture, asked for once
  const nodes = new Map();    // place -> { app, group, node, x, y }; a place is "group|app"
  const lines = new Map();    // line id -> { a, b, g, ... }, and "side|group|…" for the faint sides
  const buttons = new Map();  // group -> its Start or Stop
  let shapes = [], looseApps = [];
  let picked = null, room = { w: 600, h: 180 }, size = { w: 0, h: 0 };
  const placeOf = (group, key) => `${group}|${key}`;

  const world = el('div', { class: 'map-world' });
  const svg = draw('svg', {});
  const band = draw('line', { class: 'map-band', visibility: 'hidden' });
  svg.append(band);
  world.append(svg);
  root.append(world);
  // Where the user put things: group -> app -> [x, y].
  const kept = prefs.map && typeof prefs.map === 'object' ? prefs.map : {};
  const isPoint = (p) => Array.isArray(p) && p.length === 2 && p.every(Number.isFinite);
  const save = () => savePrefs({ map: kept });

  /*── Where everything stands ──*/
  // The corners of a shape, around its middle.
  function corners(n) {
    if (n === 1) return [[0, 0]];
    if (n === 2) return [[-50, 0], [50, 0]];
    const r = n === 3 ? 56 : Math.max(58, 40 / Math.sin(Math.PI / n));
    const first = -90 - (n % 2 ? 0 : 180 / n);
    return Array.from({ length: n }, (_, i) => {
      const a = (first + (360 / n) * i) * Math.PI / 180;
      return [Math.cos(a) * r * 1.12, Math.sin(a) * r * 0.86];
    });
  }
  // The space some points take up, with room for names and a button under them.
  const boxOf = (points, button) => ({
    l: Math.min(...points.map((p) => p[0])) - HALF, r: Math.max(...points.map((p) => p[0])) + HALF,
    t: Math.min(...points.map((p) => p[1])) - DOWN, b: Math.max(...points.map((p) => p[1])) + DOWN + (button ? 26 : 0),
  });
  const meet = (a, b) => a.l < b.r && b.l < a.r && a.t < b.b && b.t < a.b;

  function layout() {
    const goal = new Map(), taken = [];
    // What the user placed comes first; an app that is new in such a shape
    // stays where it stood, or goes to the right of the others.
    const auto = [];
    for (const s of shapes) {
      const own = kept[s.group] || splitOff(s);
      if (!own || !s.apps.some((a) => isPoint(own[a.key]))) { auto.push(s); continue; }
      for (const a of s.apps) {
        if (isPoint(own[a.key])) continue;
        const now = [...nodes.values()].find((n) => n.app.key === a.key && n.group !== s.group && !shapes.some((o) => o.group === n.group));
        const box = boxOf(s.apps.map((o) => own[o.key]).filter(isPoint));
        own[a.key] = now && now.group !== LOOSE ? [now.x, now.y] : [box.r + HALF, (box.t + box.b) / 2];
      }
      kept[s.group] = own;
      const points = s.apps.map((a) => own[a.key]);
      s.apps.forEach((a, i) => goal.set(placeOf(s.group, a.key), points[i]));
      taken.push(boxOf(points, true));
    }
    const free = [...looseApps.map((a) => a.key), MORE];
    for (const key of free) {
      const p = kept[LOOSE]?.[key];
      if (isPoint(p)) { goal.set(placeOf(LOOSE, key), p); taken.push(boxOf([p])); }
    }
    // The rest from left to right, beside what is there.
    let x = 8;
    const put = (points, button) => {
      const own = boxOf(points, button);
      const w = own.r - own.l, h = own.b - own.t;
      const y = Math.max(0, (room.h - h) / 2);
      for (let hit = true; hit;) {
        const box = { l: x, r: x + w, t: y, b: y + h };
        hit = taken.find((o) => meet(o, box));
        if (hit) x = hit.r + SPACE;
      }
      const at = points.map((p) => [p[0] - own.l + x, p[1] - own.t + y]);
      x += w + (button ? SPACE : 2);
      return at;
    };
    for (const s of auto) put(corners(s.apps.length), true).forEach((p, i) => goal.set(placeOf(s.group, s.apps[i].key), p));
    for (const key of free) if (!goal.has(placeOf(LOOSE, key))) goal.set(placeOf(LOOSE, key), put([[0, 0]])[0]);
    return goal;
  }
  // A shape that came loose from one the user had arranged keeps its places.
  function splitOff(s) {
    const [, from] = Object.entries(kept).find(([group, own]) => group !== LOOSE && s.apps.every((a) => isPoint(own[a.key]))
      && !shapes.find((o) => o.group === group)?.apps.some((a) => s.apps.some((b) => b.key === a.key))) || [];
    return from ? Object.fromEntries(s.apps.map((a) => [a.key, [...from[a.key]]])) : null;
  }

  /*── Drawing ──*/
  function ends(p, q) {
    const dx = q.x - p.x, dy = q.y - p.y, len = Math.hypot(dx, dy) || 1;
    const ux = dx / len, uy = dy / len, rim = Math.min(RIM, len / 2);
    return [p.x + ux * rim, p.y + uy * rim, q.x - ux * rim, q.y - uy * rim];
  }
  function putLine(l) {
    const [x1, y1, x2, y2] = ends(nodes.get(l.a), nodes.get(l.b)).map((n) => Math.round(n * 10) / 10);
    l.at = [x1, y1, x2, y2];
    for (const n of l.wires) { n.setAttribute('x1', x1); n.setAttribute('y1', y1); n.setAttribute('x2', x2); n.setAttribute('y2', y2); }
    if (!l.dots) return;
    l.dots[0].setAttribute('cx', x1); l.dots[0].setAttribute('cy', y1);
    l.dots[1].setAttribute('cx', x2); l.dots[1].setAttribute('cy', y2);
    const turn = Math.round(Math.atan2(y2 - y1, x2 - x1) * 180 / Math.PI);
    l.heads[0].setAttribute('transform', `translate(${x1} ${y1}) rotate(${turn + 180})`);
    l.heads[1].setAttribute('transform', `translate(${x2} ${y2}) rotate(${turn})`);
  }
  // Put some apps at their place, with their lines and their shape's button.
  function put(moved) {
    const groups = new Set();
    for (const id of moved) {
      const n = nodes.get(id);
      n.node.style.transform = `translate(${Math.round(n.x) - HALF}px, ${Math.round(n.y) - UP}px)`;
      groups.add(n.group);
    }
    for (const l of lines.values()) if (moved.has(l.a) || moved.has(l.b)) putLine(l);
    for (const group of groups) {
      const b = buttons.get(group);
      if (!b) continue;
      const own = appsIn(group);
      const x = own.reduce((sum, n) => sum + n.x, 0) / own.length, y = Math.max(...own.map((n) => n.y));
      b.style.transform = `translate(${Math.round(x)}px, ${Math.round(y) + DOWN}px) translateX(-50%)`;
    }
  }
  const appsIn = (group) => [...nodes.values()].filter((n) => n.group === group);
  // The name goes above an app whose lines go down.
  function names() {
    for (const [id, n] of nodes) {
      const far = [...lines.values()].filter((l) => l.dots && (l.a === id || l.b === id)).map((l) => nodes.get(l.a === id ? l.b : l.a).y - n.y);
      n.node.classList.toggle('is-above', far.length > 0 && far.reduce((a, b) => a + b, 0) / far.length > 20);
    }
  }
  function fit() {
    let w = 0, h = 0;
    for (const n of nodes.values()) { w = Math.max(w, n.x + HALF + 6); h = Math.max(h, n.y + DOWN + (n.group ? 26 : 0)); }
    w = Math.max(Math.ceil(w), room.w); h = Math.max(Math.ceil(h), room.h);
    if (w === size.w && h === size.h) return;
    size = { w, h };
    world.style.width = `${w}px`; world.style.height = `${h}px`;
    svg.setAttribute('width', w); svg.setAttribute('height', h);
  }

  // Glide to the new places.
  let glide = 0;
  function settle(goal, atOnce) {
    cancelAnimationFrame(glide);
    const ways = [];
    for (const [id, [x, y]] of goal) {
      const n = nodes.get(id);
      if (!n) continue;
      if (atOnce || !n.shown || calm.matches) { n.x = x; n.y = y; n.shown = true; } else if (Math.abs(n.x - x) + Math.abs(n.y - y) > 0.5) ways.push([id, n, n.x, n.y, x, y]);
    }
    put(new Set(nodes.keys()));
    const end = () => { names(); fit(); };
    if (!ways.length) { end(); return; }
    holdPictures(200);
    const ids = new Set(ways.map((w) => w[0]));
    const begun = performance.now();
    const step = (now) => {
      const t = Math.min(1, Math.max(0, now - begun) / 140), e = 1 - (1 - t) ** 3;
      for (const [, n, x0, y0, x, y] of ways) { n.x = x0 + (x - x0) * e; n.y = y0 + (y - y0) * e; }
      put(ids);
      if (t < 1) glide = requestAnimationFrame(step); else end();
    };
    glide = requestAnimationFrame(step);
  }

  function makeApp(app, group) {
    const more = app.key === MORE;
    const face = el('span', { class: 'map-face', 'aria-hidden': 'true' }, more ? '+' : app.file ? '{ }' : app.name.slice(0, 2));
    const node = el('button', { type: 'button', class: `map-app${more ? ' map-more' : ''}`, title: more ? 'Add an app to connect' : `${app.name}: drag to move, drag its + to another app to connect` },
      face, el('span', { class: 'map-name' }, app.name), more ? null : el('span', { class: 'map-port', 'aria-hidden': 'true' }, '+'));
    if (!more) node.setAttribute('aria-label', `${app.name}, menu. Arrow keys move it`);
    Object.assign(node.dataset, { app: app.key, group });
    if (!app.file && !more) {
      if (!icons.has(app.key)) icons.set(app.key, invoke('tool_icon', { tool_id: app.key }).catch(() => null));
      icons.get(app.key).then((icon) => {
        if (typeof icon === 'string' && icon) face.replaceChildren(el('img', { src: `data:image/png;base64,${icon}`, alt: '', draggable: 'false' }));
      });
    }
    return node;
  }

  let built = '';
  function build() {
    const want = new Map(shapes.flatMap((s) => s.apps.map((a) => [placeOf(s.group, a.key), [a, s.group]])));
    for (const a of [...looseApps, { key: MORE, name: 'Add app' }]) want.set(placeOf(LOOSE, a.key), [a, LOOSE]);
    const old = new Map(nodes);
    for (const [id, [app, group]] of want) {
      if (nodes.has(id)) continue;
      // An app that joined, left or changed its shape glides from where it was.
      const was = [...old].find(([key, n]) => n.app.key === app.key && !want.has(key))?.[1];
      const n = { app, group, node: makeApp(app, group), x: was?.x ?? 0, y: was?.y ?? 0, shown: Boolean(was) };
      nodes.set(id, n);
      world.append(n.node);
    }
    for (const [id, n] of old) if (!want.has(id)) { n.node.remove(); nodes.delete(id); }

    const seen = new Set();
    for (const s of shapes) {
      s.lines.forEach((l) => {
        seen.add(l.id);
        let line = lines.get(l.id);
        if (!line) {
          const g = draw('g', { tabindex: '0', role: 'button', 'data-line': l.id });
          const tip = draw('title', {}), hit = draw('line', { class: 'map-hit' }), wire = draw('line', { class: 'map-wire' });
          const dots = [draw('circle', { class: 'map-end', r: 4 }), draw('circle', { class: 'map-end', r: 4 })];
          // Just before the dot it points at.
          const heads = ['a', 'b'].map((end) => draw('path', { class: `map-head at-${end}`, d: 'M-6 0L-17 -6V6Z' }));
          g.append(tip, hit, wire, ...dots, ...heads);
          svg.append(g);
          line = { g, tip, dots, heads, wires: [hit, wire] };
          lines.set(l.id, line);
        }
        Object.assign(line, { a: placeOf(s.group, l.a), b: placeOf(s.group, l.b) });
      });
      // Sides without a link: faint, so it still reads as one shape.
      const n = s.apps.length;
      if (n > 2) s.apps.forEach((a, i) => {
        const b = s.apps[(i + 1) % n];
        if (s.lines.some((l) => [l.a, l.b].includes(a.key) && [l.a, l.b].includes(b.key))) return;
        const id = `side|${s.group}|${a.key}|${b.key}`;
        seen.add(id);
        if (lines.has(id)) return;
        const g = draw('line', { class: 'map-side-line' });
        svg.prepend(g);
        lines.set(id, { g, wires: [g], a: placeOf(s.group, a.key), b: placeOf(s.group, b.key) });
      });
      if (!buttons.has(s.group)) {
        const b = el('button', { type: 'button', class: 'button map-toggle', onclick: () => on.toggle(s.group) });
        buttons.set(s.group, b);
        world.append(b);
      }
    }
    for (const [id, l] of lines) if (!seen.has(id)) { l.g.remove(); lines.delete(id); }
    for (const [group, b] of buttons) if (!shapes.some((s) => s.group === group)) { b.remove(); buttons.delete(group); }
    svg.append(band);
  }

  // list: [{ group, name, apps: [{ key, name, file }], lines: [{ id, a, b, way ('ab', 'ba' or 'both'), name, state, says }], on, busy, stuck }]
  function show(list, loose) {
    shapes = list; looseApps = loose;
    const key = JSON.stringify([list.map((s) => [s.group, s.apps, s.lines.map((l) => [l.id, l.a, l.b])]), loose]);
    if (key !== built) {
      const first = !built;
      built = key;
      build();
      settle(layout(), first);
    }
    for (const s of list) {
      for (const l of s.lines) {
        const { g, tip } = lines.get(l.id);
        const look = `map-line is-${l.state} goes-${l.way}${l.id === picked ? ' is-picked' : ''}`;
        if (g.getAttribute('class') !== look) g.setAttribute('class', look);
        const words = `${l.name}, ${l.says}`;
        if (tip.textContent !== words) { tip.textContent = words; g.setAttribute('aria-label', words); }
      }
      const b = buttons.get(s.group), text = s.busy ? 'Starting…' : s.on ? 'Stop' : 'Start';
      if (b.textContent !== text) b.textContent = text;
      if (b.disabled !== (s.busy || s.stuck)) b.disabled = s.busy || s.stuck;
      b.classList.toggle('primary', !s.on);
      const words = `${text} ${s.name}`;
      if (b.getAttribute('aria-label') !== words) b.setAttribute('aria-label', words);
    }
  }

  function pick(id) {
    if (picked === id) return;
    for (const line of [picked, id]) lines.get(line)?.g.classList.toggle('is-picked', line === id);
    picked = id;
  }

  new ResizeObserver(([entry]) => {
    const { width, height } = entry.contentRect;
    if (!width || !height || (width === room.w && height === room.h)) return;
    const tall = height !== room.h;
    room = { w: Math.floor(width), h: Math.floor(height) };
    if (built && !drag) { if (tall) settle(layout(), true); else fit(); }
  }).observe(root);

  // Remember where the apps of a group stand now.
  function keepPlaces(group, only) {
    const own = kept[group] ||= {};
    for (const n of appsIn(group)) if (!only || n.app.key === only) own[n.app.key] = [Math.round(n.x), Math.round(n.y)];
    // Shapes that are gone need no places.
    for (const g of Object.keys(kept)) if (g !== LOOSE && !shapes.some((s) => s.group === g)) delete kept[g];
    save();
  }
  function tidy(group) {
    delete kept[group];
    if (group === LOOSE) kept[LOOSE] = {};
    save();
    settle(layout());
  }

  /*── Mouse and keyboard ──*/
  const what = (n) => ({ key: n.app.key, group: n.group });
  const idOf = (node) => placeOf(node.dataset.group, node.dataset.app);
  // The app under a point: from the known places, nothing is measured.
  const appAt = (x, y, except) => {
    for (const [id, n] of nodes) if (n.app.key !== MORE && !except.has(id) && Math.hypot(n.x - x, n.y - y) < 26) return n;
    return null;
  };
  let drag = null, frame = 0;

  root.addEventListener('pointerdown', (e) => {
    if (e.button !== 0 || drag || e.target.closest('.map-toggle, .map-more')) return;
    const line = e.target.closest('.map-line'), app = e.target.closest('.map-app');
    const r = root.getBoundingClientRect();
    const left = r.left - root.scrollLeft, top = r.top - root.scrollTop;
    const x = e.clientX - left, y = e.clientY - top;
    const d = { left, top, x0: x, y0: y, x, y, clientX: e.clientX, clientY: e.clientY, pointer: e.pointerId, over: null, move: new Set() };
    if (line) {
      // The end that is nearer to the mouse comes along; the other one stays.
      const l = lines.get(line.dataset.line), [x1, y1, x2, y2] = l.at;
      const near = Math.hypot(x1 - x, y1 - y) < Math.hypot(x2 - x, y2 - y);
      Object.assign(d, { kind: 'line', line: line.dataset.line, g: l.g, end: near ? 'a' : 'b', from: near ? [x2, y2] : [x1, y1], skip: new Set([l.a, l.b]) });
    } else if (app) {
      const id = idOf(app), n = nodes.get(id);
      const port = e.target.closest('.map-port');
      Object.assign(d, { kind: port ? 'draw' : 'app', app: n, node: app, from: [n.x, n.y], skip: new Set([id]) });
      if (!port) d.move.add(id);
    } else {
      // Between the apps of a shape: all of it.
      const s = shapes.find((o) => { const b = boxOf(appsIn(o.group).map((n) => [n.x, n.y])); return x > b.l && x < b.r && y > b.t && y < b.b; });
      if (s) {
        Object.assign(d, { kind: 'shape', group: s.group });
        for (const [id, n] of nodes) if (n.group === s.group) d.move.add(id);
      } else Object.assign(d, { kind: 'view', from: [root.scrollLeft, root.scrollTop] });   // slides the picture
    }
    d.starts = [...d.move].map((id) => [nodes.get(id), nodes.get(id).x, nodes.get(id).y]);
    drag = d;
    root.setPointerCapture(e.pointerId);
  });

  root.addEventListener('pointermove', (e) => {
    if (!drag) return;
    drag.x = e.clientX - drag.left; drag.y = e.clientY - drag.top;
    if (!drag.on) {
      if (Math.hypot(drag.x - drag.x0, drag.y - drag.y0) < 5) return;
      drag.on = true;
      cancelAnimationFrame(glide);
      S.dragging = true;
      root.classList.add('is-dragging');
      if (drag.kind === 'line' || drag.kind === 'draw') {
        band.setAttribute('x1', drag.from[0]); band.setAttribute('y1', drag.from[1]);
        band.setAttribute('x2', drag.x); band.setAttribute('y2', drag.y);
        band.setAttribute('visibility', 'visible');
        drag.g?.classList.add('is-moving');
      }
    }
    if (!frame) frame = requestAnimationFrame(follow);
  });

  // Once per frame, however often the mouse reports.
  function follow() {
    frame = 0;
    const d = drag;
    if (!d?.on) return;
    if (d.kind === 'view') { root.scrollTo(d.from[0] - d.x + d.x0, d.from[1] - d.y + d.y0); return; }
    if (d.kind === 'line' || d.kind === 'draw') { band.setAttribute('x2', d.x); band.setAttribute('y2', d.y); } else {
      // The whole of it stays inside.
      const inside = (at, all, low, high) => Math.min(Math.max(at, low - Math.min(...all)), Math.max(low, high) - Math.max(...all));
      const dx = inside(d.x - d.x0, d.starts.map((s) => s[1]), HALF, size.w - HALF);
      const dy = inside(d.y - d.y0, d.starts.map((s) => s[2]), DOWN, size.h - DOWN);
      for (const [n, x, y] of d.starts) { n.x = x + dx; n.y = y + dy; }
      put(d.move);
    }
    const over = d.kind === 'shape' ? null : appAt(d.x, d.y, d.skip);
    if (over === d.over) return;
    d.over?.node.classList.remove('is-over');
    d.over = over;
    if (!over) return;
    over.node.classList.add('is-over');
    // Ask now whether it works: the answer is there when the mouse is let go.
    if (d.kind === 'line') on.aimLine(d.line, d.end, what(over)); else on.aim(what(d.app), what(over));
  }

  function finish(drop) {
    const d = drag;
    if (!d) return;
    if (d.on && drop) follow();   // where the mouse is now, not a frame ago
    cancelAnimationFrame(frame);
    frame = 0;
    drag = null;
    S.dragging = false;
    if (root.hasPointerCapture(d.pointer)) root.releasePointerCapture(d.pointer);
    if (!d.on) {
      if (drop && d.kind === 'line') on.open(d.line);
      else if (drop && d.app) on.app(what(d.app), d.node);
      return;
    }
    root.classList.remove('is-dragging');
    band.setAttribute('visibility', 'hidden');
    d.over?.node.classList.remove('is-over');
    d.g?.classList.remove('is-moving');
    const back = () => settle(new Map([...d.move].map((id, i) => [id, [d.starts[i][1], d.starts[i][2]]])));
    if (!drop) back();
    else if (d.kind === 'line') { if (d.over) on.moveLine(d.line, d.end, what(d.over)); }
    else if (d.over) { back(); on.connect(what(d.app), what(d.over)); }
    else if (d.kind === 'app') {
      // A shape one app of which was moved stays as it is now, all of it.
      keepPlaces(d.app.group, d.app.group === LOOSE ? d.app.app.key : null);
      settle(layout());
    } else if (d.kind === 'shape') { keepPlaces(d.group); settle(layout()); }
    on.idle();
  }
  root.addEventListener('pointerup', (e) => {
    // The last bit of the way may come only with this event.
    if (drag) { drag.x = e.clientX - drag.left; drag.y = e.clientY - drag.top; }
    finish(true);
  });
  root.addEventListener('pointercancel', () => finish(false));
  window.addEventListener('blur', () => finish(false));
  root.addEventListener('click', (e) => { const more = e.target.closest('.map-more'); if (more) on.more(more); });
  root.addEventListener('contextmenu', (e) => {
    const line = e.target.closest('.map-line'), app = e.target.closest('.map-app:not(.map-more)');
    if (line || app) e.preventDefault();
    if (line) on.line(line.dataset.line, e.clientX, e.clientY);
    else if (app) on.app(what(nodes.get(idOf(app))), app);
  });
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && drag) { e.preventDefault(); e.stopPropagation(); finish(false); } }, true);
  root.addEventListener('keydown', (e) => {
    const line = e.target.closest('.map-line'), app = e.target.closest('.map-app:not(.map-more)');
    const step = { ArrowLeft: [-10, 0], ArrowRight: [10, 0], ArrowUp: [0, -10], ArrowDown: [0, 10] }[e.key];
    if (app && step) {
      e.preventDefault();
      const id = idOf(app), n = nodes.get(id);
      n.x = Math.max(HALF, n.x + step[0]);
      n.y = Math.min(Math.max(DOWN, n.y + step[1]), size.h - DOWN);
      put(new Set([id])); fit();
      keepPlaces(n.group, n.group === LOOSE ? n.app.key : null);
      return;
    }
    if ((e.key !== 'Enter' && e.key !== ' ') || (!line && !app)) return;
    e.preventDefault();
    if (app) { on.app(what(nodes.get(idOf(app))), app); return; }
    on.open(line.dataset.line);
  });

  return {
    show, pick, tidy,
    lineNode: (id) => lines.get(id)?.g,
    isPlaced: (group, key) => Boolean(group === LOOSE ? kept[LOOSE]?.[key] : kept[group]),
  };
};
