/* The size of each app in the workspace, one of two ways (Edit menu, prefs.sizing):
   free    every app has a size and a place of its own, over or beside the
           others, like windows on a desktop. Changing one leaves the rest.
   shared  the apps fill the workspace together (the plan in views.js): pulling
           the gap between two makes one bigger and the other smaller.
   Loaded before views.js; uses its globals later. */

const APP_MIN = { w: 240, h: 150 };
const isFree = () => prefs.sizing !== 'shared';
const clamp = (n, low, high) => Math.min(Math.max(n, low), Math.max(low, high));

function setSizing(way) {
  if (way === prefs.sizing) return;
  if (fullId) leaveFull();
  if (way === 'free') {
    // The apps stay where they are now. One alone fills the workspace both ways.
    const all = freeBoxes(), seen = [...sheetsById.values()].filter((s) => !s.node.hidden).map((s) => [s.key, s.node.getBoundingClientRect()]);
    els.sheets.classList.remove('is-planned');   // which has an edge of its own
    const from = els.sheets.getBoundingClientRect();
    for (const [key, r] of seen.length > 1 ? seen : []) all[key] = { x: r.left - from.left, y: r.top - from.top, w: r.width, h: r.height };
    savePrefs({ free: all });
  }
  savePrefs({ sizing: way });
  setArranging(false);
  for (const s of sheetsById.values()) freshPicture(s);
}

// Pulling something with the mouse: the windows let go and pictures follow.
function pull(e, node, move, end) {
  e.preventDefault();
  node.setPointerCapture(e.pointerId);
  node.classList.add('is-active');
  els.app.classList.add('is-resizing');
  placeLoop();
  const stop = () => {
    node.removeEventListener('pointermove', move);
    for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) node.removeEventListener(n, stop);
    node.classList.remove('is-active');
    els.app.classList.remove('is-resizing');
    end();
    placeLoop();
  };
  node.addEventListener('pointermove', move);
  for (const n of ['pointerup', 'pointercancel', 'lostpointercapture']) node.addEventListener(n, stop);
}

/* ── Free ── */
let free;   // view name -> { x, y, w, h } in the workspace; the last one lies on top. alone: the user chose no size, so it fills the workspace while no other app is there
function freeBoxes() {
  if (!free) {
    free = {};
    for (const [k, b] of Object.entries(prefs.free || {})) if (b && ['x', 'y', 'w', 'h'].every((n) => Number.isFinite(b[n]))) free[k] = { x: b.x, y: b.y, w: b.w, h: b.h, ...(b.alone || b.w >= 1e5 ? { alone: true } : {}) };
  }
  return free;
}
// Always whole inside the workspace. The size the user chose is kept for when there is room again.
function fitted(b) {
  const { clientWidth: W, clientHeight: H } = els.sheets;
  const w = clamp(b.w, Math.min(APP_MIN.w, W), W), h = clamp(b.h, Math.min(APP_MIN.h, H), H);
  return { x: clamp(b.x, 0, W - w), y: clamp(b.y, 0, H - h), w, h };
}
const boxNow = (s) => fitted(s.fills ? { x: 0, y: 0, w: 1e5, h: 1e5 } : freeBoxes()[s.key]);
// The biggest space beside these boxes, or null when none is of use.
function spaceBeside(taken) {
  const { clientWidth: W, clientHeight: H } = els.sheets, gap = 12;   // room for the edges of both
  const l = Math.min(...taken.map((b) => b.x)), r = Math.max(...taken.map((b) => b.x + b.w)) + gap;
  const t = Math.min(...taken.map((b) => b.y)), b = Math.max(...taken.map((o) => o.y + o.h)) + gap;
  return [{ x: 0, y: 0, w: l - gap, h: H }, { x: r, y: 0, w: W - r, h: H }, { x: 0, y: 0, w: W, h: t - gap }, { x: 0, y: b, w: W, h: H - b }]
    .filter((o) => o.w >= 320 && o.h >= 200).sort((a, o) => o.w * o.h - a.w * a.h)[0] || null;
}
function layFree(visible) {
  const { clientWidth: W, clientHeight: H } = els.sheets;
  if (!W || !H) return;
  const all = freeBoxes();
  let added = false;
  // One app fills the workspace. With a second one each gets a size of its own,
  // beside the other: behind it, a full one would seem to grow and shrink with it.
  const one = [...sheetsById.values()].filter((s) => visible.includes(s) || s.min).length < 2;
  const open = (s) => !all[s.key] || all[s.key].w >= 1e5;
  for (const s of fullId ? [] : visible) {
    if (!(one ? !all[s.key] : open(s))) continue;
    added = true;
    const taken = visible.filter((v) => !open(v)).map((v) => fitted(all[v.key])), n = taken.length;
    all[s.key] = one ? { x: 0, y: 0, w: 1e5, h: 1e5, alone: true }
      : { ...(n ? spaceBeside(taken) || { x: 40 * n, y: 32 * n, w: W * 0.62, h: H * 0.7 } : { x: 0, y: 0, w: (W - 12) / 2, h: H }), alone: true };
  }
  if (added) window.studio?.settled?.();
  const order = Object.keys(all);
  for (const s of sheetsById.values()) {
    const shown = visible.includes(s);
    s.frame ||= makeFrame(s);
    s.frame.hidden = !shown || Boolean(fullId);
    if (!shown) continue;
    s.fills = one && Boolean(all[s.key]?.alone);
    const b = fullId ? { x: 0, y: 0, w: W, h: H } : boxNow(s);
    s.level = order.indexOf(s.key);
    s.node.style.zIndex = 2 * s.level + 1;
    s.frame.style.zIndex = 2 * s.level;
    for (const node of [s.node, s.frame]) for (const k of 'xywh') node.style.setProperty(`--${k}`, `${b[k]}px`);
  }
}
/** Undo: the apps go back to these places. */
function placeApps(boxes, shape) {
  if (fullId) leaveFull();
  free = boxes;
  plan = shape;
  savePrefs({ free, plan });
  arrange();
  placeLoop();
  for (const s of sheetsById.values()) freshPicture(s);
}
function dropFrame(s) { s.frame?.remove(); s.frame = null; }
function setBox(s, b) {
  freeBoxes()[s.key] = fitted(b);
  layOut();
  placeLoop();
}
// On top of the others.
function raise(s) {
  const all = freeBoxes();
  if (!isFree() || !all[s.key] || Object.keys(all).at(-1) === s.key) return;
  const b = all[s.key];
  delete all[s.key];
  all[s.key] = b;
  savePrefs({ free: all });
  layOut();
  placeLoop();
}
// In sight, and no other app lies over it.
const onTop = (s) => isVisible(s) && (!isFree() || Boolean(fullId) || !holesIn(s, true).length);
function moveFree(s, dx, dy) {
  const { clientWidth: W, clientHeight: H } = els.sheets;
  const b = boxNow(s);
  // One that fills the workspace has nowhere to go: it gets smaller first.
  if (b.w > W - 2 && b.h > H - 2) Object.assign(b, { x: W * 0.15, w: W * 0.7, h: H * 0.7 });
  setBox(s, { ...b, x: b.x + dx, y: b.y + dy });
  savePrefs({ free });
}
// `side`: the edges that move, such as 'r' or 'tl'.
function pulled(b, side, dx, dy) {
  const { clientWidth: W, clientHeight: H } = els.sheets;
  const to = { ...b };
  if (side.includes('r')) to.w = clamp(b.w + dx, Math.min(APP_MIN.w, W), W - b.x);
  if (side.includes('b')) to.h = clamp(b.h + dy, Math.min(APP_MIN.h, H), H - b.y);
  if (side.includes('l')) { to.x = clamp(b.x + dx, 0, b.x + b.w - Math.min(APP_MIN.w, W)); to.w = b.x + b.w - to.x; }
  if (side.includes('t')) { to.y = clamp(b.y + dy, 0, b.y + b.h - Math.min(APP_MIN.h, H)); to.h = b.y + b.h - to.y; }
  return to;
}
// The edge around an app: pull it to change the size.
function makeFrame(s) {
  const frame = el('div', { class: 'sheet-frame' });
  const sideAt = (e) => {
    const r = frame.getBoundingClientRect(), at = (n) => e.clientX - r.left < n ? 'l' : r.right - e.clientX < n ? 'r' : '';
    const up = (n) => (e.clientY - r.top < n ? 't' : r.bottom - e.clientY < n ? 'b' : '');
    return up(at(9) ? 20 : 9) + at(up(9) ? 20 : 9);
  };
  frame.addEventListener('pointermove', (e) => { if (!frame.classList.contains('is-active')) frame.dataset.side = sideAt(e); });
  frame.addEventListener('pointerdown', (e) => {
    const side = sideAt(e);
    if (e.button !== 0 || !side) return;
    frame.dataset.side = side;
    raise(s);
    const b = boxNow(s);
    pull(e, frame, (ev) => setBox(s, pulled(b, side, ev.clientX - e.clientX, ev.clientY - e.clientY)), () => { savePrefs({ free }); freshPicture(s); });
  });
  els.sheets.append(frame);
  return frame;
}
// Where other apps lie over this one: its window is cut out there, so the
// mouse reaches the app on top.
function holesIn(s, always = false) {
  if (!isFree() || (covered && !always) || fullId || !isVisible(s)) return [];
  const r = s.node.getBoundingClientRect(), gap = 6;   // --gap in style.css
  return [...sheetsById.values()].filter((o) => o !== s && isVisible(o) && !o.node.hidden && !o.dragged && o.level > s.level).map((o) => {
    const b = o.node.getBoundingClientRect();
    return [b.left - gap, b.top - gap, b.width + 2 * gap, b.height + 2 * gap];
  }).filter(([x, y, w, h]) => x < r.right && y < r.bottom && x + w > r.left && y + h > r.top);
}

/* ── Shared ── */
const seams = new Map();   // which apps are on its two sides -> the handle in the gap
function seamsOf(p, visible, out = []) {
  if (!p || typeof p === 'string') return out;
  const kids = p.parts.map((x, i) => ({ i, names: namesIn(x).filter((k) => visible.has(k)) })).filter((k) => k.names.length);
  kids.slice(1).forEach((b, n) => out.push({ node: p, a: kids[n], b }));
  for (const x of p.parts) seamsOf(x, visible, out);
  return out;
}
function drawSeams(p, all) {
  const box = new Map(all.map((b) => [b.key, b])), kept = new Set();
  for (const seam of all.length > 1 && !fullId ? seamsOf(p, box) : []) {
    const row = seam.node.way === 'row', at = row ? 'x' : 'y', size = row ? 'w' : 'h';
    const span = (names, from, long) => {
      const bs = names.map((k) => box.get(k)), low = Math.min(...bs.map((b) => b[from]));
      return [low, Math.max(...bs.map((b) => b[from] + b[long])) - low];
    };
    const [aAt, aSize] = span(seam.a.names, at, size), [, bSize] = span(seam.b.names, at, size);
    const [from, long] = span([...seam.a.names, ...seam.b.names], row ? 'y' : 'x', row ? 'h' : 'w');
    // How many pixels a side needs so that every app in it stays usable.
    const need = (names, whole) => Math.max(...names.map((k) => (APP_MIN[size] * whole) / box.get(k)[size]));
    Object.assign(seam, { row, aAt, aSize, bSize, needA: need(seam.a.names, aSize), needB: need(seam.b.names, bSize) });
    const key = [seam.node.way, ...seam.a.names, '|', ...seam.b.names].join(' ');
    kept.add(key);
    if (!seams.has(key)) seams.set(key, makeSeam());
    const node = seams.get(key);
    node.seam = seam;
    const name = (names) => names.map((k) => sheetName(sheetsById.get(k))).join(' and ');
    node.className = `resizer seam resizer-${row ? 'v' : 'h'}${node.classList.contains('is-active') ? ' is-active' : ''}`;
    node.setAttribute('aria-orientation', row ? 'vertical' : 'horizontal');
    node.setAttribute('aria-label', `Resize ${name(seam.a.names)} and ${name(seam.b.names)}`);
    node.setAttribute('aria-valuenow', String(Math.round((100 * aSize) / (aSize + bSize))));
    Object.assign(node.style, row ? { left: `${aAt + aSize}%`, top: `${from}%`, height: `${long}%`, width: '' }
      : { top: `${aAt + aSize}%`, left: `${from}%`, width: `${long}%`, height: '' });
  }
  for (const [key, node] of seams) if (!kept.has(key)) { node.remove(); seams.delete(key); }
}
function setSeam(node, share) {
  const { node: p, a, b, row, aSize, bSize, needA, needB } = node.seam;
  const long = (els.sheets[row ? 'offsetWidth' : 'offsetHeight'] * (aSize + bSize)) / 100;
  const to = needA + needB > long ? needA / (needA + needB) : clamp(share, needA / long, 1 - needB / long);
  p.at ||= p.parts.map(() => 1);
  const both = p.at[a.i] + p.at[b.i];
  p.at[a.i] = both * to;
  p.at[b.i] = both * (1 - to);
  layOut();
  placeLoop();
}
function makeSeam() {
  const node = el('div', { role: 'separator', tabindex: '0' });
  const keep = () => { savePrefs({ plan }); for (const s of sheetsById.values()) freshPicture(s); };
  const step = (n) => {
    fixPlan();
    const { row, aSize, bSize } = node.seam;
    setSeam(node, aSize / (aSize + bSize) + (n * 100) / (els.sheets[row ? 'offsetWidth' : 'offsetHeight'] * (aSize + bSize)));
    keep();
  };
  node.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    fixPlan();
    pull(e, node, (ev) => {
      const { row, aAt, aSize, bSize } = node.seam, r = els.sheets.getBoundingClientRect();
      const at = row ? (100 * (ev.clientX - r.left)) / r.width : (100 * (ev.clientY - r.top)) / r.height;
      setSeam(node, (at - aAt) / (aSize + bSize));
    }, keep);
  });
  node.addEventListener('dblclick', () => { fixPlan(); setSeam(node, 0.5); keep(); });
  node.addEventListener('keydown', (e) => {
    const n = (node.seam.row ? { ArrowLeft: -16, ArrowRight: 16 } : { ArrowUp: -16, ArrowDown: 16 })[e.key];
    if (!n) return;
    e.preventDefault();
    step(n * (e.shiftKey ? 4 : 1));
  });
  els.sheets.append(node);
  return node;
}
