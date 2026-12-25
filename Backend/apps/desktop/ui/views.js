/* The workspace sheets: connected apps shown and used inside Taricha.
   The app's own window lies exactly over its sheet (screens_helper.rs) and
   takes the mouse and keyboard. The sheet holds a picture of it, for while the
   window is unseen: when Taricha has something over it, or it is moving.
   All apps put inside share the workspace side by side. Their own buttons
   work here: close, minimize, and maximize to fill the workspace. Dragged by
   its title bar, or anywhere on it while Arrange is on, an app goes to the
   side of another one where it is let go.
   An app can have several windows here, each with a sheet of its own.
   Loaded before state.js, which draws at once; uses its globals later. */

const PLACE_EVERY = 100;    // ms between two looks at where the sheets are; changes are told at once
const PLACE_IDLE = 250;     // the same, with no app in sight
const PLACE_ASLEEP = 1000;  // the same with lighter pictures; the helper tells when something changes
const SHOT_GAP = 60;        // shortest wait between two pictures
const SHOT_ASLEEP = 1000;   // the same while the app's own window shows
const ADDON_GAP = 600;      // the same, for pictures an add-on sends
const RETRY_AFTER = 3000;
const LOOK_WAIT = 8000;     // for the helper to say which windows are there
const OPEN_WAIT = 60000;    // a big app can take this long to start
const sheetsById = new Map();   // view name -> its sheet: blender, blender#2...
const restNext = new Set();     // apps that wait for Open, also when they run already
const freshNext = new Set();    // apps to open here in a window of their own
const windowNext = new Map();   // app -> its window on the desktop that comes in
let fullId = null;              // the view that fills the workspace
let windowsHere = null;         // can this system show other apps' windows?
const pause = (ms) => new Promise((r) => setTimeout(r, ms));

const viewName = (id, slot) => (slot > 1 ? `${id}#${slot}` : id);
const sheetsOf = (id) => [...sheetsById.values()].filter((s) => s.tool.id === id);
// "Blender", or "Blender 2" when there are more.
const sheetName = (s) => (s.slot > 1 || sheetsOf(s.tool.id).filter(isOpen).length > 1 ? `${s.tool.name} ${s.slot}` : s.tool.name);

function renderSheets() {
  const shown = state.tools.filter((t) => t.connected && isInside(t));
  for (const sheet of [...sheetsById.values()]) {
    if (!shown.some((t) => t.id === sheet.tool.id)) dropSheet(sheet);
  }
  for (const t of shown) {
    const old = sheetsOf(t.id);
    for (const sheet of old) { sheet.tool = t; sheet.wake?.(); }
    if (!old.length) addSheet(t, 1);
  }
  arrange();
  watchDesktop();
}
function addSheet(t, slot) {
  const sheet = makeSheet(t, slot);
  sheetsById.set(sheet.key, sheet);
  els.sheets.append(sheet.node);
  runSheet(sheet);
  return sheet;
}
function dropSheet(sheet) {
  sheet.gone = true;
  sheet.node.remove();
  dropFrame(sheet);
  sheetsById.delete(sheet.key);
  if (fullId === sheet.key) fullId = null;
}

const isOpen = (sheet) => Boolean(sheet) && sheet.seen && !sheet.closed;
// No place in the workspace before the app's window is there. `note`: the
// Taricha has something to say in it. `measured`: see `boxOf`.
let measured = null;
const isVisible = (sheet) => sheet === measured || ((sheet.seen || sheet.note) && !sheet.min && !sheet.closed && (!fullId || fullId === sheet.key));

// Who is in sight: all apps side by side, or the one that fills the workspace.
function arrange() {
  const names = [];
  for (const sheet of sheetsById.values()) {
    const visible = isVisible(sheet);
    sheet.node.hidden = !visible;
    if (visible) names.push(sheetName(sheet));
  }
  layOut();
  // Only of use with something to put an app beside, or room to move in.
  arrangeButton.hidden = names.length < (isFree() ? 1 : 2) && !arranging;
  // Taricha mark shows in the empty workspace and steps aside for sheets.
  const stage = document.getElementById('stage');
  stage.classList.toggle('has-sheets', names.length > 0);
  stage.classList.toggle('is-full', Boolean(fullId));
  // Copying a window is screen capture: always say when it is on.
  const status = document.getElementById('statusCapture');
  status.textContent = names.length ? `Screen capture: on (${names.join(', ')})` : 'Screen capture: off';
  status.classList.toggle('is-live', names.length > 0);
  renderTaskbar();
  placeLoop();
}

/* The taskbar: an icon for every connected app, under the arrow in the
   activity bar. A click opens the app beside the others. When it is open
   already, a menu lists its windows and opens more, inside or outside. */
const taskButtons = new Map();   // tool id -> its button
function renderTaskbar() {
  const open = prefs.taskbar === true;
  const toggle = document.getElementById('taskbarToggle');
  const list = document.getElementById('taskbar');
  toggle.setAttribute('aria-expanded', String(open));
  toggle.title = open ? 'Hide connected apps' : 'Show connected apps';
  list.hidden = !open;
  if (!open) return;
  const apps = state.tools.filter((t) => t.connected && t.opens);
  for (const [id, button] of taskButtons) {
    if (apps.some((t) => t.id === id)) continue;
    button.remove();
    taskButtons.delete(id);
  }
  for (const t of apps) {
    let button = taskButtons.get(t.id);
    if (!button) {
      button = el('button', {
        type: 'button', class: 'task', 'aria-haspopup': 'menu', onclick: () => taskClick(t.id),
        oncontextmenu: (e) => { e.preventDefault(); taskMenu(t.id); },
      },
        el('span', { class: 'task-letters', 'aria-hidden': 'true' }, t.name.slice(0, 2)));
      taskButtons.set(t.id, button);
      list.append(button);
      drawIcon(t.id, button);
    }
    const all = sheetsOf(t.id), up = all.filter(isOpen);
    const now = !all.length ? 'not open here' : all.some((s) => s.opening) ? 'opening' : !up.length ? 'not open' : up.some(isVisible) ? 'in the workspace' : up.every((s) => s.min) ? 'minimized' : 'open';
    button.classList.toggle('is-shown', now === 'in the workspace');
    button.classList.toggle('is-open', now === 'minimized' || now === 'open');
    button.classList.toggle('is-opening', now === 'opening' || clicked.has(t.id));
    button.title = up.length > 1 ? `${t.name}, ${now}, ${up.length} windows` : `${t.name}, ${now}`;
    button.dataset.count = up.length > 1 ? up.length : '';
    button.setAttribute('aria-label', button.title);
  }
  document.getElementById('taskbarEmpty').hidden = apps.length > 0;
}

// The app's own icon; its first letters stay when there is none.
async function drawIcon(id, button) {
  const icon = await invoke('tool_icon', { tool_id: id }).catch(() => null);
  if (typeof icon === 'string' && icon) button.replaceChildren(el('img', { src: `data:image/png;base64,${icon}`, alt: '', draggable: 'false' }));
}

document.getElementById('taskbarToggle').addEventListener('click', () => {
  savePrefs({ taskbar: prefs.taskbar !== true });
  renderTaskbar();
});
document.getElementById('taskbarEmpty').addEventListener('click', () => setSideView('bridges'));

const clicked = new Set();   // apps whose click is still being handled
const outsideToo = new Set();   // apps opened outside from their icon
async function taskClick(id) {
  const t = state.tools.find((x) => x.id === id);
  if (!t || clicked.has(id)) return;
  const all = sheetsOf(id), up = all.filter(isOpen);
  if (up.length === 1 && (up[0].min || !onTop(up[0])) && !all.some((s) => s.opening)) { bringBack(up[0]); return; }
  // An impatient second click must not open the menu over the app that came up.
  if (all.some((s) => performance.now() - Math.max(s.cameAt || 0, s.opening ? s.openedAt : 0) < 1000)) return;
  if (up.length || all.some((s) => s.opening) || outsideToo.has(id) || (t.live && !isInside(t))) { taskMenu(id); return; }
  await taskOpen(t);
}
async function taskOpen(t, how) {
  clicked.add(t.id);
  taskButtons.get(t.id)?.classList.add('is-opening');   // shows at once that the click counted
  try {
    if (how !== 'outside' && !isInside(t)) {
      if (how) freshNext.add(t.id);
      await setToolMode(t.id, 'inside');
    }
    await openTool(state.tools.find((x) => x.id === t.id) || t, how);
  } finally {
    clicked.delete(t.id);
    renderTaskbar();
  }
}

// A menu at a place on the page. items: 'sep', { label, mark, note, danger,
// disabled, run } or null. Esc and Tab give the focus back to `back`. With
// `toggles`, `back` is a button that closes the menu again with a second click.
let closePopup = null, popupButton = null;
function popup(name, x, y, items, back, toggles = false) {
  closePopup?.();
  const menu = el('div', { class: 'menu task-menu', role: 'menu', 'aria-label': name }, items.filter(Boolean).map((i) => (i === 'sep'
    ? el('div', { class: 'menu-sep', role: 'separator' })
    : el('button', {
      type: 'button', class: `menu-item${i.danger ? ' danger-text' : ''}`, role: 'menuitem', tabindex: '-1', disabled: i.disabled,
      onclick: () => { close(); if (toggles) back.focus(); i.run(); },
    }, el('span', { class: 'menu-check', 'aria-hidden': 'true' }, i.mark || ''), el('span', {}, i.label), el('span', { class: 'menu-key' }, i.note || '')))));
  const away = (e) => { if (!menu.contains(e.target) && !(toggles && back.contains(e.target))) close(); };
  const close = () => {
    closePopup = popupButton = null;
    menu.remove();
    document.removeEventListener('pointerdown', away, true);
    window.removeEventListener('blur', close);
    placeLoop();
  };
  closePopup = close;
  if (toggles) popupButton = back;
  menu.addEventListener('keydown', (e) => {
    const all = [...menu.querySelectorAll('.menu-item:not(:disabled)')];
    const at = all.indexOf(document.activeElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key];
    if (to !== undefined) { e.preventDefault(); all.at(to % all.length).focus(); }
    else if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); close(); if (back?.isConnected) back.focus(); }
  });
  document.body.append(menu);
  menu.style.left = `${Math.max(8, Math.min(x, window.innerWidth - menu.offsetWidth - 8))}px`;
  menu.style.top = `${Math.max(8, Math.min(y, window.innerHeight - menu.offsetHeight - 8))}px`;
  menu.querySelector('.menu-item:not(:disabled)')?.focus();
  document.addEventListener('pointerdown', away, true);
  window.addEventListener('blur', close);
  placeLoop();   // windows under the menu let the mouse through
}

/* The windows of connected apps on the desktop. One that is dropped on the
   workspace may come inside, and an app's menu lists them. */
let watched = '';   // what the core was last told
const desktopWindows = () => invoke('outside_windows', { page: pageBox() });
function watchDesktop() {
  const apps = state.tools.filter((t) => t.connected && t.opens).map((t) => t.id);
  if (windowsHere === false || (!apps.length && !watched) || (prefs.loadLate && !sheetsById.size && !watched)) return;
  const { w, h, scale, room } = pageBox();
  const now = JSON.stringify([apps, w, h, scale, room]);
  if (now === watched) return;
  watched = now;
  desktopWindows().catch(() => { watched = ''; });
}
async function bringIn(id, window) {
  const t = state.tools.find((x) => x.id === id);
  if (!t?.connected) return;
  if (isInside(t)) { await showInside(t, 'inside', window); return; }
  windowNext.set(id, window);
  await setToolMode(id, 'inside');
}
function askInside({ tool, window, title }) {
  const t = state.tools.find((x) => x.id === tool);
  if (!t?.connected || document.querySelector('dialog[open]')) return;
  studio.ask({
    title: `Put ${t.name} inside?`, text: `This window moves into Taricha: ${title}`, ok: 'Put inside', no: 'Leave on the desktop',
    run: async () => { bringIn(tool, window); },
    // Taricha came up for the question: the window goes back on top.
    closed: () => invoke('focus_tool', { tool_id: tool, window }).catch(() => {}),
  });
}

// The windows of one app, and more of them.
async function taskMenu(id) {
  const t = state.tools.find((x) => x.id === id);
  const button = taskButtons.get(id);
  if (!t || !button) return;
  if (popupButton === button) { closePopup(); return; }   // a second click on the icon closes it
  // The menu doesn't wait long for them: an app that hangs could hold it up.
  const outside = windowsHere === false ? [] : (await Promise.race([desktopWindows().catch(() => []), pause(150).then(() => [])])).filter((w) => w.tool === id);
  if (!button.isConnected) return;
  const windows = sheetsOf(id).filter(isOpen).sort((a, b) => a.slot - b.slot).map((s) => ({
    label: sheetName(s), mark: isVisible(s) ? '●' : '', note: onTop(s) ? 'Minimize' : 'Show', run: () => (onTop(s) ? minimize(s) : bringBack(s)),
  }));
  const r = button.getBoundingClientRect();
  popup(t.name, r.right + 6, r.top, [
    ...windows, windows.length ? 'sep' : null,
    ...outside.map((w) => ({ label: `Put inside: ${w.title.length > 40 ? `${w.title.slice(0, 39)}…` : w.title}`, run: () => bringIn(id, w.window) })), outside.length ? 'sep' : null,
    windowsHere === false ? null : { label: 'New window inside', mark: '+', run: () => taskOpen(t, 'inside') },
    // A view that waits for its window would take this one.
    sheetsOf(id).some((s) => s.opening) ? null : { label: 'New window outside', mark: '+', run: () => taskOpen(t, 'outside') },
  ], button, true);
}

// The core puts the app back from maximized when it sees the new number.
function leaveFull() {
  const sheet = sheetsById.get(fullId);
  fullId = null;
  if (sheet) sheet.show += 1;
}
function minimize(sheet) {
  if (fullId === sheet.key) leaveFull();
  sheet.min = true;
  arrange();
}
function bringBack(sheet) {
  if (fullId && fullId !== sheet.key) leaveFull();
  sheet.min = false;
  sheet.show += 1;
  sheet.again = true;
  raise(sheet);
  arrange();
  sheet.wake?.();
}

// Before an app is opened: get its place in the workspace ready. `up`: it is
// running already and only had to be shown. `slot`: which view waits for it.
// how: 'inside' for one more window here, 'outside' for one in its own place.
// window: the one on the desktop that comes in.
async function showInside(t, how, window = 0) {
  const all = sheetsOf(t.id);
  if (how === 'outside') {
    outsideToo.add(t.id);
    // An empty view must not take the window that opens outside.
    for (const s of all) if (!isOpen(s) && !s.opening) { if (s.slot > 1) dropSheet(s); else s.closed = s.resting = true; }
    arrange();
    return {};
  }
  if (windowsHere === false) for (const s of all) s.closed = s.resting = false;
  if (!all.length || windowsHere === false) return {};
  const up = all.find(isOpen);
  if (up && !how) { bringBack(up); return { up: true }; }
  if (!how && all.some((s) => s.opening)) return { up: true };
  let sheet = all.find((s) => !isOpen(s) && !s.opening);
  if (!sheet) {
    let slot = 1;
    while (sheetsById.has(viewName(t.id, slot))) slot += 1;
    sheet = addSheet(t, slot);
  }
  sheet.closed = sheet.resting = sheet.seen = sheet.note = sheet.min = false;
  sheet.opening = true;
  sheet.window = window;
  sheet.openedAt = performance.now();
  sheet.state = '';
  sheet.shown = '';
  sheet.body.replaceChildren();
  sheet.show += 1;
  sheet.more = how === 'inside';
  if (sheet.more) sheet.fresh = true;
  els.sheets.append(sheet.node);   // beside the apps already there
  arrange();
  // The core first looks which windows are there, so it knows the new one.
  await invoke('warm_screens').catch(() => {});
  sheet.openedAt = performance.now();
  while (!sheet.gone && !sheet.state && performance.now() - sheet.openedAt < LOOK_WAIT) await pause(20);
  // busy: it is running, but still loading
  return { up: !sheet.more && (isOpen(sheet) || sheet.state === 'busy'), slot: sheet.slot };
}
function openFailed(t, slot = 1) {
  const sheet = sheetsById.get(viewName(t.id, slot));
  if (!sheet) return;
  sheet.opening = false;
  if (slot > 1) dropSheet(sheet);
  arrange();
}

// What the app's window did since the last look, its own buttons included.
function follow(sheet, now, show) {
  if (sheet.gone || show !== sheet.show) return;   // asked before the last click
  const id = sheet.key;
  // Dragged by its title bar.
  const [what, x, y, dx, dy] = now.split(':');
  if (what === 'drag') { sheet.dragged = true; if (!isFree()) showDrop(sheet, Number(x), Number(y)); return; }
  if (what === 'drop') { if (!isFree()) putBeside(sheet, Number(x), Number(y)); else if (!fullId) moveFree(sheet, Number(dx) || 0, Number(dy) || 0); }
  if (sheet.dragged) { sheet.dragged = false; dropMark.hidden = true; }
  if (what === 'drop') return;
  const full = now.includes('+full'), used = now.includes('+used');
  now = now.split('+')[0];
  // The user went to it: on top of the apps it lies under.
  if (used && !sheet.used) raise(sheet);
  sheet.used = used;
  const before = [sheet.min, sheet.closed, sheet.opening, sheet.seen, sheet.note, fullId].join();
  sheet.note = false;
  if (now === 'closed') {
    if (sheet.opening && performance.now() - sheet.openedAt > OPEN_WAIT) {
      sheet.opening = false;
      showStatus(sheet.more ? `${sheet.tool.name} didn't open another window. Some apps allow only one.` : `${sheet.tool.name} didn't open.`, true);
      if (sheet.more || sheet.slot > 1) sheet.closed = true;
    }
    if (sheet.seen && !sheet.opening && !sheet.closed) { sheet.closed = true; sheet.min = false; sheet.window = 0; sheet.closedAt = performance.now(); if (fullId === id) fullId = null; }
    // Its place waits a moment: a start screen makes way for the real window.
    if (sheet.closed && sheet.slot > 1 && performance.now() - (sheet.closedAt || 0) > 25000) { dropSheet(sheet); arrange(); return; }
  } else if (now === 'busy') {
    if (sheet.opening && performance.now() - sheet.openedAt > OPEN_WAIT) { sheet.opening = false; if (sheet.slot > 1) sheet.closed = true; }
  } else {
    if (!sheet.seen || sheet.closed || sheet.opening) sheet.cameAt = performance.now();
    if (sheet.opening && fullId && fullId !== id) leaveFull();   // it takes its place beside the others now
    sheet.fresh = false;   // this is its window now, also if the helper starts anew
    sheet.seen = true;
    sheet.closed = sheet.opening = false;
  }
  // Its maximize button: fill the workspace, or go back beside the others.
  if (full && fullId !== id) { leaveFull(); fullId = id; sheet.again = true; }
  else if (!full && fullId === id && ['ok', 'live', 'minimized'].includes(now)) { fullId = null; sheet.again = true; }
  if (now === 'minimized') sheet.min = true;
  else if (now === 'wanted') {
    // Reached with Alt+Tab while it was out of sight.
    sheet.min = false;
    if (fullId && fullId !== id) leaveFull();
    sheet.node.hidden = false;
    sheet.node.scrollIntoView({ block: 'nearest' });
  }
  sheet.state = now;
  if (before !== [sheet.min, sheet.closed, sheet.opening, sheet.seen, sheet.note, fullId].join()) { arrange(); renderChips(); }
  if (!sheet.parked) windowNote(sheet, now);
}

function makeSheet(t, slot) {
  const body = el('div', { class: 'sheet-body' });
  const grip = el('button', { type: 'button', class: 'sheet-grip', 'aria-label': `Move ${t.name}: drag it, or use the arrow keys` },
    el('span', { class: 'sheet-grip-name' }, `Drag ${t.name}`));
  const node = el('article', { class: 'sheet', 'aria-label': t.name }, body, grip);
  const sheet = {
    tool: t, slot, key: viewName(t.id, slot), node, body, shown: '', state: '', again: true, parked: false,
    show: 0, fresh: slot === 1 && freshNext.delete(t.id), window: (slot === 1 && windowNext.get(t.id)) || 0, min: false, closed: false, opening: false, seen: false,
  };
  windowNext.delete(t.id);
  if (restNext.delete(t.id)) sheet.closed = sheet.resting = true;
  makeMovable(sheet, grip);
  return sheet;
}

// A line of text in place of the picture.
function say(sheet, text) {
  const key = `text:${text}`;
  if (sheet.shown === key) return;
  sheet.shown = key;
  sheet.body.replaceChildren(el('div', { class: 'sheet-note', role: 'status' }, el('p', {}, text)));
}
// The same, also when the app has no place in the workspace yet.
function tell(sheet, text) {
  say(sheet, text);
  if (!sheet.note) { sheet.note = true; arrange(); }
}

// size: how big it is on the screen. Without it the picture fits its place.
async function showPicture(sheet, src, title, size) {
  const image = el('img', { alt: '', src });
  await image.decode();   // or the old one would show in the new size
  if (sheet.gone) return;
  frame(sheet, 'img');
  sheet.img.replaceWith(image);
  sheet.img = image;
  sizePicture(sheet, size);
  sheet.node.setAttribute('aria-label', title ? `${sheet.tool.name}: ${title}` : sheet.tool.name);
}
function sizePicture(sheet, size) {
  const dots = window.devicePixelRatio || 1;
  if (size) Object.assign(sheet.img.style, { width: `${size[0] / dots}px`, height: `${size[1] / dots}px` });
}
// kind: 'img', or 'canvas' for pictures that change in parts.
function frame(sheet, kind) {
  if (sheet.shown === kind) return;
  sheet.shown = kind;
  sheet.img = el(kind, kind === 'img' ? { alt: '' } : { 'aria-hidden': 'true' });
  // The mouse reaches the app by itself; this button is for the keyboard.
  sheet.body.replaceChildren(el('button', {
    type: 'button', class: 'sheet-picture', 'aria-label': `Use ${sheet.tool.name}`, onclick: () => goTo(sheet),
  }, sheet.img));
}
// A whole picture, or the part of it that changed: its left and top edge, and
// the size of the whole.
async function paint(sheet, src, part, size) {
  const image = new Image();
  image.src = src;
  await image.decode();
  if (sheet.gone) return;
  const [x, y, w, h] = part || [0, 0, image.naturalWidth, image.naturalHeight];
  if (part && (sheet.shown !== 'canvas' || sheet.img.width !== w || sheet.img.height !== h)) {
    sheet.again = true;   // it belongs to a picture that isn't here
    return;
  }
  frame(sheet, 'canvas');
  if (!part) { sheet.img.width = w; sheet.img.height = h; }
  sheet.img.getContext('2d').drawImage(image, x, y);
  sizePicture(sheet, size);
}

function showText(sheet, view) {
  if (sheet.shown !== 'lines') {
    sheet.shown = 'lines';
    sheet.pre = el('pre', { class: 'sheet-lines', tabindex: '0' });
    sheet.body.replaceChildren(sheet.pre);
  }
  if (sheet.pre.textContent !== view.text) sheet.pre.textContent = view.text;
  sheet.node.setAttribute('aria-label', view.title ? `${sheet.tool.name}: ${baseOf(view.title)}` : sheet.tool.name);
}
const baseOf = (path) => String(path).split(/[\\/]/).pop();

async function goTo({ tool, slot }) {
  try { await invoke('focus_tool', { tool_id: tool.id, slot }); } catch (e) { reportError(`Go to ${tool.name}`, e); }
}

// Command-line tools have nothing to show in any mode.
function noWindow(sheet) {
  const t = sheet.tool;
  if (t.opens) return false;
  tell(sheet, `${t.name} has no window, so there is nothing to show here.`);
  return true;
}

function freshPicture(sheet) {
  sheet.still = 0;
  sheet.again = true;
  sheet.wake?.();
}

// Ask for one picture after another, for as long as the sheet is on screen.
async function runSheet(sheet) {
  if (windowsHere === null) windowsHere = await invoke('windows_supported').catch(() => false) === true;
  // Its picture must follow a new size at once, not at the next look.
  new ResizeObserver(() => { if (!sheet.node.hidden) { freshPicture(sheet); placeLoop(); } }).observe(sheet.body);
  while (!sheet.gone) {
    const asked = performance.now();
    let wait;
    try {
      if (document.hidden || (windowsHere && sheet.parked) || noWindow(sheet)) wait = RETRY_AFTER;
      else wait = windowsHere ? await windowFrame(sheet) : await addonFrame(sheet);
    } catch (e) {
      if (!sheet.gone) { tell(sheet, errText(e)); sheet.again = true; }
      wait = RETRY_AFTER;
    }
    // A slow app gets asked less, so the pictures never hold up its work.
    const least = Math.min(performance.now() - asked, RETRY_AFTER);
    await pause(Math.min(least, wait));
    // A refresh or scrolling into view ends the rest of the wait.
    await Promise.race([pause(Math.max(0, wait - least)), new Promise((r) => { sheet.wake = r; })]);
  }
}

// While something is dragged in Taricha the pictures stand still: drawing
// one takes longer than a frame, and the drag would stutter.
let heldUntil = 0;
function holdPictures(ms) { heldUntil = performance.now() + ms; }
const isHeld = () => window.studio.dragging || performance.now() < heldUntil;

async function windowFrame(sheet) {
  if (isHeld()) return 40;
  if (!['ok', 'live'].includes(sheet.state)) { sheet.again = true; return PLACE_EVERY; }
  const again = sheet.again;
  sheet.again = false;
  const light = prefs.lightPictures === true;
  const shot = await invoke('shot_tool', { tool_id: sheet.tool.id, slot: sheet.slot, again, parts: light && !again });
  if (sheet.gone) return 0;
  if (isHeld()) { sheet.again = true; return 40; }
  const came = shot.state === 'ok' || shot.state === 'part', src = `data:image/jpeg;base64,${shot.image}`;
  if (came && light) await paint(sheet, src, shot.part, shot.size);
  else if (came) await showPicture(sheet, src, '', shot.size);
  else if (shot.state !== 'same') sheet.again = true;
  // Its own window shows. Hardly ever a picture then: each holds up its drawing.
  if (!covered && !sheet.again) return SHOT_ASLEEP;
  // The user is in another program, not in Taricha or an app in it.
  if (light && !document.hasFocus() && ![...sheetsById.values()].some((s) => s.state === 'live')) return SHOT_ASLEEP;
  if (came) { sheet.still = 0; return SHOT_GAP; }
  // Nothing moves in it: look less often, so the app in use gets the time.
  sheet.still = Math.min((sheet.still || 0) + 1, 8);
  return 100 + sheet.still * 50;
}

// Where windows can't be shown (macOS, Linux): pictures from the add-on.
async function addonFrame(sheet) {
  const t = sheet.tool;
  if (t.link !== 'live') {
    tell(sheet, `${t.name} can be shown here on Windows only for now.`);
    return RETRY_AFTER;
  }
  if (!t.live) {
    if (sheet.seen || sheet.note) { sheet.seen = sheet.note = false; arrange(); }
    return RETRY_AFTER;
  }
  const view = await invoke('view_tool', { tool_id: t.id });
  if (sheet.gone || !view) return ADDON_GAP;
  if (!sheet.seen || sheet.note) { sheet.seen = true; sheet.note = false; arrange(); }
  if (typeof view.text === 'string') showText(sheet, view);
  else if (typeof view.image === 'string' && /^image\/(png|jpeg|svg\+xml)$/.test(view.type)) await showPicture(sheet, `data:${view.type};base64,${view.image}`, view.title);
  else say(sheet, `${t.name} sent something Taricha can't show.`);
  return ADDON_GAP;
}

function windowNote(sheet, why) {
  const t = sheet.tool;
  if (why === 'busy') say(sheet, `${t.name} is busy. It comes back when it answers.`);
  else if (why === 'denied') say(sheet, `Windows doesn't let Taricha reach ${t.name}'s window. This happens when the app runs as administrator.`);
}

/* How the apps share the workspace. In equal boxes (style.css) until the user
   drags one or changes a size; from then on by a plan: a view name, or a row or column of
   plans, { way: 'row' | 'col', parts: [...], at: [...] }. `at`: how big each
   part is next to the others; all equal without it. Views that are out of
   sight keep their place in it. Apps with a size of their own: sizes.js. */
let plan;   // read from the settings when first needed
const dropMark = document.getElementById('dropMark');

// From the saved settings: only what a plan can be.
function readPlan(p, deep = 0) {
  if (typeof p === 'string') return p;
  if (!p || !['row', 'col'].includes(p.way) || !Array.isArray(p.parts) || deep > 20) return null;
  const at = Array.isArray(p.at) && p.at.length === p.parts.length && p.at.every((n) => n > 0 && n < 1e9) ? p.at : undefined;
  return tidy(p.way, p.parts.map((x) => readPlan(x, deep + 1)), at);
}
// Without the empty parts, and no row inside a row.
function tidy(way, parts, at) {
  const sized = at || parts.some((p) => p?.way === way && p.at);
  const all = parts.map((p, i) => [p, at?.[i] ?? 1]).filter(([p]) => p)
    .flatMap(([p, n]) => (p.way === way ? p.parts.map((x, i) => [x, n * shareOf(p, i)]) : [[p, n]]));
  if (all.length < 2) return all[0]?.[0] || null;
  return { way, parts: all.map(([p]) => p), ...(sized && { at: all.map(([, n]) => n) }) };
}
const shareOf = (p, i) => (p.at ? p.at[i] / p.at.reduce((a, b) => a + b) : 1 / p.parts.length);
const only = (p, keep) => (!p ? null : typeof p === 'string' ? (keep(p) ? p : null) : tidy(p.way, p.parts.map((x) => only(x, keep)), p.at));
const namesIn = (p) => (!p ? [] : typeof p === 'string' ? [p] : p.parts.flatMap(namesIn));
function insert(p, target, key, side) {
  const way = side === 'left' || side === 'right' ? 'row' : 'col';
  const first = side === 'left' || side === 'top';
  const pair = first ? [key, target] : [target, key];
  if (typeof p === 'string') return p === target ? { way, parts: pair } : p;
  if (p.way === way && p.parts.includes(target)) {
    return { way, parts: p.parts.flatMap((x) => (x === target ? pair : [x])), ...(p.at && { at: p.at.flatMap((n, i) => (p.parts[i] === target ? [n / 2, n / 2] : [n])) }) };
  }
  return tidy(p.way, p.parts.map((x) => insert(x, target, key, side)), p.at);
}
// The equal boxes as a plan: rows of what is beside each other.
function planOfBoxes(sheets) {
  const rows = new Map();
  for (const s of sheets) {
    const top = Math.round(s.node.getBoundingClientRect().top);
    rows.set(top, [...(rows.get(top) || []), s]);
  }
  const left = (s) => s.node.getBoundingClientRect().left;
  return tidy('col', [...rows].sort((a, b) => a[0] - b[0]).map(([, row]) => tidy('row', row.sort((a, b) => left(a) - left(b)).map((s) => s.key))));
}
function boxes(p, x = 0, y = 0, w = 100, h = 100) {
  if (typeof p === 'string') return [{ key: p, x, y, w, h }];
  let from = 0;
  return p.parts.flatMap((part, i) => {
    const at = from, share = shareOf(p, i);
    from += share;
    return p.way === 'row' ? boxes(part, x + w * at, y, w * share, h) : boxes(part, x, y + h * at, w, h * share);
  });
}
// The equal boxes become the user's own plan, as soon as one is changed.
let equal = null;
function fixPlan() { plan ||= equal; }

function layOut() {
  const visible = [...sheetsById.values()].filter(isVisible);
  els.sheets.classList.toggle('is-free', isFree());
  if (isFree()) {
    els.sheets.classList.remove('is-planned');
    els.sheets.style.minWidth = els.sheets.style.minHeight = '';
    drawSeams(null, []);
    layFree(visible);
    return;
  }
  for (const s of sheetsById.values()) { dropFrame(s); s.node.style.zIndex = ''; }
  if (plan === undefined) plan = readPlan(prefs.plan);
  equal = null;
  if (!plan && visible.length > 1) {
    els.sheets.classList.remove('is-planned');
    els.sheets.style.minWidth = els.sheets.style.minHeight = '';
    equal = planOfBoxes(visible);
  }
  const shape = plan || equal;
  els.sheets.classList.toggle('is-planned', Boolean(shape));
  if (!shape) { drawSeams(null, []); return; }
  // A view that is new here shares the biggest box.
  if (plan) for (const s of visible) {
    if (namesIn(plan).includes(s.key)) continue;
    const now = only(plan, (k) => visible.some((v) => v.key === k));
    if (!now) { plan = tidy('row', [plan, s.key]); continue; }
    const { clientWidth: W, clientHeight: H } = els.sheets;
    const big = boxes(now).sort((a, b) => b.w * b.h - a.w * a.h)[0];
    plan = insert(plan, big.key, s.key, big.w * W >= big.h * H ? 'right' : 'bottom');
  }
  const all = boxes(only(plan || equal, (k) => visible.some((v) => v.key === k)) || '');
  for (const b of all) {
    const node = sheetsById.get(b.key)?.node;
    if (node) for (const [k, v] of [['--x', b.x], ['--y', b.y], ['--w', b.w], ['--h', b.h]]) node.style.setProperty(k, `${v}%`);
  }
  // Never smaller than usable: the workspace scrolls instead.
  els.sheets.style.minWidth = fullId ? '' : `${Math.min(240 * (100 / Math.min(...all.map((b) => b.w), 100)), 2400)}px`;
  els.sheets.style.minHeight = fullId ? '' : `${Math.min(150 * (100 / Math.min(...all.map((b) => b.h), 100)), 2400)}px`;
  drawSeams(plan || equal, all.filter((b) => sheetsById.has(b.key)));
}

// The app under the mouse and the side of it that is nearest.
function dropAt(sheet, x, y) {
  if (fullId) return null;
  for (const s of sheetsById.values()) {
    if (s === sheet || !isVisible(s)) continue;
    const r = s.node.getBoundingClientRect();
    if (x < r.left || x > r.right || y < r.top || y > r.bottom) continue;
    const near = { left: (x - r.left) / r.width, right: (r.right - x) / r.width, top: (y - r.top) / r.height, bottom: (r.bottom - y) / r.height };
    const side = Object.keys(near).sort((a, b) => near[a] - near[b])[0];
    return { key: s.key, side, r };
  }
  return null;
}
function showDrop(sheet, x, y) {
  const to = dropAt(sheet, x, y);
  dropMark.hidden = !to;
  if (!to) return;
  const { r, side } = to;
  const wide = side === 'top' || side === 'bottom', w = wide ? r.width : r.width / 2, h = wide ? r.height / 2 : r.height;
  Object.assign(dropMark.style, {
    left: `${side === 'right' ? r.right - w : r.left}px`, top: `${side === 'bottom' ? r.bottom - h : r.top}px`, width: `${w}px`, height: `${h}px`,
  });
}
function putBeside(sheet, x, y, side) {
  const to = dropAt(sheet, x, y);
  if (!to) return;   // let go elsewhere: it goes back to its place
  if (side) to.side = side;
  plan ||= planOfBoxes([...sheetsById.values()].filter(isVisible));
  plan = insert(only(plan, (k) => k !== sheet.key), to.key, sheet.key, to.side);
  savePrefs({ plan });
  sheet.again = true;
  arrange();
}

/* Arrange: the apps' windows let the mouse through, so every app can be
   dragged by any part of its picture, also those without a free title bar. */
let arranging = false;
function setArranging(on) {
  if (on && fullId) leaveFull();
  arranging = on;
  document.getElementById('stage').classList.toggle('is-arranging', on);
  arrangeButton.setAttribute('aria-pressed', String(on));
  if (!on) for (const s of sheetsById.values()) s.stopMove();
  showStatus(!on ? 'Arranging is off' : isFree() ? 'Drag an app to where you want it. Press Esc when you are done.' : 'Drag an app onto the side of another one. Press Esc when you are done.');
  arrange();
}
const arrangeButton = document.getElementById('arrangeApps');
arrangeButton.addEventListener('click', () => setArranging(!arranging));
document.addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && arranging && !document.querySelector('dialog[open], .menu:not([hidden])')) { e.preventDefault(); setArranging(false); }
});
function makeMovable(sheet, grip) {
  let from = null;
  const stop = () => {
    from = null;
    sheet.moving = false;
    sheet.node.classList.remove('is-moving');
    sheet.node.style.transform = '';
    dropMark.hidden = true;
  };
  grip.addEventListener('pointerdown', (e) => {
    if (e.button !== 0) return;
    grip.setPointerCapture(e.pointerId);
    from = { x: e.clientX, y: e.clientY };
    raise(sheet);
  });
  grip.addEventListener('pointermove', (e) => {
    if (!from) return;
    const dx = e.clientX - from.x, dy = e.clientY - from.y;
    if (!sheet.moving && Math.abs(dx) + Math.abs(dy) < 6) return;
    sheet.moving = true;
    sheet.node.classList.add('is-moving');
    sheet.node.style.transform = `translate(${dx}px, ${dy}px)`;
    if (!isFree()) showDrop(sheet, e.clientX, e.clientY);
  });
  grip.addEventListener('pointerup', (e) => {
    const moved = sheet.moving, { x, y } = from || {};
    stop();
    if (moved && isFree()) moveFree(sheet, e.clientX - x, e.clientY - y);
    else if (moved) putBeside(sheet, e.clientX, e.clientY);
  });
  sheet.stopMove = stop;
  grip.addEventListener('pointercancel', stop);
  // With the keyboard: past the app that is next in that direction. With a
  // place of its own: a step that way, or with Shift that much bigger.
  grip.addEventListener('keydown', (e) => {
    const side = { ArrowLeft: 'left', ArrowRight: 'right', ArrowUp: 'top', ArrowDown: 'bottom' }[e.key];
    if (!side) return;
    e.preventDefault();
    if (isFree()) {
      const dx = side === 'left' ? -16 : side === 'right' ? 16 : 0, dy = side === 'top' ? -16 : side === 'bottom' ? 16 : 0;
      raise(sheet);
      if (!e.shiftKey) { moveFree(sheet, dx, dy); return; }
      setBox(sheet, pulled(boxNow(sheet), dx ? 'r' : 'b', dx, dy));
      savePrefs({ free });
      return;
    }
    const r = sheet.node.getBoundingClientRect();
    // The middle may be the gap between two apps: then a little beside it.
    for (const off of [0, -12, 12]) {
      const x = side === 'left' ? r.left - 20 : side === 'right' ? r.right + 20 : r.left + r.width / 2 + off;
      const y = side === 'top' ? r.top - 20 : side === 'bottom' ? r.bottom + 20 : r.top + r.height / 2 + off;
      if (dropAt(sheet, x, y)) { putBeside(sheet, x, y, side); break; }
    }
  });
}

/* Tell the core where the sheets are, 10 times a second and at every change, so each window
   stays under its picture when Taricha moves or its panels change size. */
let placing = false;
let placeNow = null;
let placeSoon = false;   // something changed: don't wait for the next look
async function placeLoop() {
  if (placing) { placeSoon = true; placeNow?.(); return; }
  placing = true;
  let any = true;
  while (any) {
    placeSoon = false;
    const all = [...sheetsById.values()];
    const sheets = windowsHere === false ? [] : all.filter((s) => s.tool.opens && !s.resting);
    any = all.length > 0;
    const shows = sheets.map((s) => s.show);
    try {
      // The last round sends an empty list: every window goes back.
      const states = await invoke('place_tools', { page: pageBox(), places: sheets.map(placeOf) });
      sheets.forEach((s, i) => follow(s, states[i], shows[i]));
    } catch (e) {
      for (const s of sheets) if (!s.gone) { s.state = ''; tell(s, errText(e)); }
      // A click or a change ends the wait.
      if (any && !placeSoon) await Promise.race([pause(RETRY_AFTER), new Promise((r) => { placeNow = r; })]);
    }
    if (any && !placeSoon) await Promise.race([pause(sheets.some((s) => !s.parked) ? PLACE_EVERY : prefs.lightPictures && !sheets.some((s) => s.opening) ? PLACE_ASLEEP : PLACE_IDLE), new Promise((r) => { placeNow = r; })]);
  }
  placing = false;
  // A sheet can appear while the last round was on its way.
  if (sheetsById.size) placeLoop();
}

// The apps follow a new size of the workspace. Not before state.js is there, which loads after this file.
addEventListener('DOMContentLoaded', () => new ResizeObserver(() => { if (sheetsById.size) layOut(); watchDesktop(); }).observe(document.querySelector('.sheets-area')));

let covered = false;   // something of Taricha lies over the workspace
function pageBox() {
  const open = (s) => [...document.querySelectorAll(s)].some((n) => !n.hidden && n.getClientRects().length > 0);
  const a = els.sheets.parentElement.getBoundingClientRect();
  // Below 820px the AI panel floats over the workspace.
  covered = arranging || open('dialog[open], .menu, #diffView') || !!document.querySelector('.app.is-resizing') || (window.innerWidth <= 820 && open('#assistant'));
  return {
    room: [a.left, a.top, a.width, a.height],
    w: window.innerWidth, h: window.innerHeight, scale: window.devicePixelRatio || 1, covered,
  };
}
// Where the sheet is. For an app that is opening: where it will be, so it can
// start there. Measured and put back at once, before anything is drawn.
function boxOf(sheet) {
  if (!sheet.opening || isVisible(sheet)) return sheet.body.getBoundingClientRect();
  const full = fullId, show = () => {
    for (const s of sheetsById.values()) s.node.hidden = !isVisible(s);
    layOut();
    document.getElementById('stage').classList.toggle('is-full', Boolean(fullId));
  };
  fullId = null;
  measured = sheet;
  show();
  const box = sheet.body.getBoundingClientRect();
  fullId = full;
  measured = null;
  show();
  return box;
}
function placeOf(sheet) {
  if (sheet.moving && sheet.place) return { ...sheet.place, show: sheet.show, holes: [] };   // only its picture moves
  const r = boxOf(sheet);
  // A window lies on whole pixels of the screen, a sheet doesn't when Windows
  // enlarges everything to 125 or 150%: the picture goes where the window is,
  // or it jumps a little each time the mouse goes on or off the app.
  const dots = window.devicePixelRatio || 1, whole = (n) => Math.round(n * dots) / dots;
  // Only the part of the sheet that shows: the window must not cover the panels.
  const a = els.sheets.parentElement.getBoundingClientRect();
  const x = Math.max(r.left, a.left), y = Math.max(r.top, a.top);
  for (const [k, v] of [['x', whole(x) - r.left], ['y', whole(y) - r.top]]) sheet.body.style.setProperty(`--snap-${k}`, `${v}px`);
  const w = Math.min(r.right, a.right) - x, h = Math.min(r.bottom, a.bottom) - y;
  const parked = w < 40 || h < 40;
  if (sheet.parked && !parked) { sheet.again = true; sheet.wake?.(); }
  sheet.parked = parked;
  if (covered && !sheet.pictured) freshPicture(sheet);
  sheet.pictured = covered;   // its picture shows, not its window
  const holes = holesIn(sheet);
  return sheet.place = { tool: sheet.tool.id, slot: sheet.slot, x, y, w: Math.max(0, w), h: Math.max(0, h), parked, min: sheet.min, show: sheet.show, fresh: sheet.fresh, window: sheet.window, full: fullId === sheet.key, holes };
}
