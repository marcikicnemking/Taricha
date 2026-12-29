// Taricha: the Bridges panel: the field picker, the list of apps, Connect and Open.
// Uses data.js and state.js.

/*──────────────────────────────────────────────
  Field (discipline) picker, at the top of the Bridges panel
──────────────────────────────────────────────*/
function renderFields() {
  const name = disciplineName(state.discipline);
  els.fieldSelect.replaceChildren(
    el('option', { value: NO_FIELD, selected: state.discipline === NO_FIELD }, 'None'),
    ...DISCIPLINES.map(([id, label]) => el('option', { value: id, selected: id === state.discipline }, label)));
  els.statusField.textContent = state.discipline === NO_FIELD ? 'No field' : name;
}

function setDiscipline(id) {
  if (id !== NO_FIELD && !DISCIPLINES.some(([k]) => k === id)) return;
  state.discipline = id;
  savePrefs({ discipline: id });
  renderFields();
  renderTools();
}

/*──────────────────────────────────────────────
  Bridges
──────────────────────────────────────────────*/
const fieldNames = (id) => toolFields(id).map(disciplineName).join(', ');

// withFields: show which fields the bridge serves (used outside the active field's group).
function toolRow(t, withFields = false) {
  // Orange dot = the app is on this computer or on the web; filled when
  // connected. Gray = app not found. The label is for screen readers and hover.
  const where = foundLabel(t);
  const dotLabel = where ? `${where}, ${connectionLabel(t)}` : connectionLabel(t);
  return el('li', { class: 'tool' + (t.connected ? ' is-connected' : '') + (isMissing(t) ? ' is-missing' : t.found ? ' is-found' : '') },
    el('span', { class: 'tool-dot', role: 'img', 'aria-label': dotLabel, title: t.found_at ? `${dotLabel}: ${t.found_at}` : dotLabel }),
    el('span', { class: 'tool-name', title: `${t.name}. Fields: ${fieldNames(t.id) || 'none listed'}` }, t.name),
    toolActions(t),
    el('span', { class: 'tool-meta' + (t.live ? ' is-live' : ''), title: [t.detail, withFields ? `For ${fieldNames(t.id)}` : null].filter(Boolean).join('. ') || null },
      toolMeta(t, withFields)),
    placeChoice(t),
    openingLine(t));
}

// Where a connected app is used: its own window, or the workspace.
// Everything put inside shares the workspace side by side.
function placeChoice(t) {
  if (!t.connected || !t.opens) return null;
  const button = (mode, label, title) => el('button', {
    type: 'button', class: 'tool-button', title, 'data-key': `${t.id} ${mode}`, 'aria-pressed': String(isInside(t) === (mode === 'inside')),
    onclick: () => setToolMode(t.id, mode),
  }, label);
  return el('span', { class: 'tool-place', role: 'group', 'aria-label': `Where to use ${t.name}` },
    button('outside', 'Outside', `${t.name} stays in its own window`),
    button('inside', 'Inside', `Use ${t.name} in the workspace, beside the other apps you put inside`));
}

// Nothing connects by itself: Connect first, then Open and Disconnect.
function toolActions(t) {
  const opening = state.opening[t.id] || {};
  const button = (key, label, onclick, main, disabled = false) => el('button', {
    type: 'button', class: `tool-button${main ? ' is-main' : ''}`, 'data-key': `${t.id} ${key}`, 'aria-label': `${label} ${t.name}`, onclick, disabled,
  }, label);
  if (!t.connected) return el('span', { class: 'tool-action' }, button('link', 'Connect', () => toggleConnection(t), true));
  return el('span', { class: 'tool-action' },
    t.opens && !isMissing(t) ? button('open', opening.busy ? 'Opening…' : 'Open', () => { state.chips[t.id] = true; renderChips(); openTool(t); }, true, Boolean(opening.busy)) : null,
    button('link', 'Disconnect', () => toggleConnection(t)));
}

function openingLine(t) {
  const s = state.opening[t.id];
  if (!s || t.live || !(s.help || s.error)) return null;
  return el('p', { class: `tool-setup${s.error ? ' inline-error' : ''}`, role: s.error ? 'alert' : 'status' }, s.error || s.help);
}

const LINK_WAIT = 60000;   // a big app can take this long to start
const openingNow = new Set();
// how: 'inside' or 'outside' for one more window of an app that may be open.
async function openTool(t, how) {
  // A double click starts it once, and so does a second Start while it loads.
  if (openingNow.has(t.id) || (!how && state.opening[t.id]?.busy)) return;
  openingNow.add(t.id);
  try { await startTool(t, how); } finally { openingNow.delete(t.id); }
}
async function startTool(t, how) {
  const { up, slot } = await showInside(t, how);
  if (up) return;
  const mine = state.opening[t.id] = { busy: true };
  state.chips[t.id] = true;   // the user picked this app: share it with the AI
  renderTools();
  try {
    const { help } = await invoke('open_tool', { tool_id: t.id, another: Boolean(how), slot });
    if (help) {
      // "Opening…" stays until the add-on links; then explain what to do.
      setTimeout(() => {
        if (state.opening[t.id] !== mine) return;
        state.opening[t.id] = { help };
        renderTools();
      }, LINK_WAIT);
    } else {
      delete state.opening[t.id];
    }
  } catch (e) {
    state.opening[t.id] = { error: errText(e) };
    showStatus(errText(e), true);
    if (how !== 'outside') openFailed(t, slot);
  }
  await refresh();
}

// What the user connected is connected again at the next start.
const remembered = () => new Set(Array.isArray(prefs.connected) ? prefs.connected : []);
function remember(ids, on) {
  const set = remembered();
  ids.forEach((id) => (on ? set.add(id) : set.delete(id)));
  savePrefs({ connected: [...set] });
}
// The apps the user last put Inside.
const insideBefore = () => new Set(Array.isArray(prefs.inside) ? prefs.inside : []);
// The apps that were open inside when Taricha closed (Edit menu, When Taricha
// starts). They are opened again, or else the workspace starts empty and apps
// that still run stay on the desktop until the user clicks Open.
const wantsSame = () => prefs.sameApps !== false;
let keepsOpen = false;   // not before they are back: the list would get lost
let openSaved = 0;
function rememberOpen() {
  if (!keepsOpen) return;
  const now = connectedTools().filter((t) => isInside(t) && sheetsOf(t.id).some((s) => isOpen(s) || s.opening)).map((t) => t.id);
  const was = Array.isArray(prefs.open) ? prefs.open : [];
  clearTimeout(openSaved);
  if (now.length === was.length && now.every((id) => was.includes(id))) return;
  // When the computer shuts down, the apps can close just before Taricha.
  if (was.every((id) => now.includes(id))) savePrefs({ open: now });
  else openSaved = setTimeout(() => savePrefs({ open: now }), 3000);
}
async function reopen(last) {
  try {
    for (const id of last) {
      const t = state.tools.find((x) => x.id === id);
      if (t && t.connected && t.opens && isInside(t) && !isMissing(t)) await openTool(t);
    }
  } finally {
    keepsOpen = true;
    rememberOpen();
  }
}
async function reconnect() {
  const ids = remembered();
  // Before there was a list, every app that runs came in.
  const last = !wantsSame() ? [] : Array.isArray(prefs.open) ? prefs.open : null;
  if (last) for (const id of insideBefore()) if (!last.includes(id)) restNext.add(id);
  await Promise.all(state.tools.filter((t) => ids.has(t.id) && !t.connected).map(async (t) => {
    try {
      await invoke('connect_tool', { tool_id: t.id });
      if (insideBefore().has(t.id)) await invoke('set_display_mode', { tool_id: t.id, mode: 'inside' });
    } catch { /* the log says why */ }
  }));
  await refresh();
  restNext.clear();
  reopen(last || []);
}

function toolMeta(t, withFields) {
  const base = isMissing(t) ? (toolLink(t.id) === 'library' ? 'Library not installed' : 'App not found')
    : t.found === 'web' && !t.live ? 'runs in your web browser'
    : t.live && !t.connected ? 'open, click Connect to use it'
    : t.connected && t.link === 'live' && !t.live ? 'connected, click Open to start it'
    : t.live ? `linked${t.version ? `, ${t.name} ${t.version}` : ''}`
    : t.connected && t.link === 'program' && t.detail ? 'program found'
    : toolLink(t.id);
  const free = freeOptions(t.id);
  if (free) return `${base}, free option: ${free}`;
  return withFields && toolFields(t.id).length ? `${base}, for ${fieldNames(t.id)}` : base;
}

const toolName = (id) => (id === 'studio' ? 'Taricha' : (state.tools.find((x) => x.id === id) || {}).name || id);
// "FreeCAD, SolveSpace" for a paid tool, preferring free apps found on this computer.
function freeOptions(id) {
  const ids = FREE_OPTIONS[id];
  if (!ids) return '';
  const here = (x) => { const t = state.tools.find((y) => y.id === x); return t && t.found && t.found !== 'missing'; };
  return [...ids].sort((a, b) => here(b) - here(a)).map(toolName).join(', ');
}

const isMissing = (t) => t.found === 'missing';
function foundLabel(t) {
  return t.found === 'installed' ? 'on this computer' : t.found === 'web' ? 'in your web browser' : t.found === 'missing' ? (toolLink(t.id) === 'library' ? 'library not installed' : 'app not found') : '';
}
// Which tab a bridge belongs in. Before the first scan everything shows under Found.
const bridgeTabOf = (t) => (isMissing(t) ? 'missing' : 'found');

// One collapsible group of bridges. key keeps its open/closed state across renders.
function toolGroup(key, label, tools, { withFields = false, defaultOpen = true, forceOpen = false } = {}) {
  const connected = tools.filter((t) => t.connected).length;
  const open = forceOpen || (state.groupOpen.has(key) ? state.groupOpen.get(key) : defaultOpen);
  const details = el('details', { class: 'tier', open },
    el('summary', { 'data-key': key },
      el('span', {}, label),
      el('span', { class: 'tier-count' }, connected ? `${connected} of ${tools.length} connected` : String(tools.length))),
    el('ul', { class: 'tool-list' }, tools.map((t) => toolRow(t, withFields))));
  details.addEventListener('toggle', () => { if (!forceOpen) state.groupOpen.set(key, details.open); });
  return details;
}

function renderBridgeTabs() {
  const found = state.tools.filter((t) => !isMissing(t)).length;
  const missing = state.tools.length - found;
  for (const b of els.bridgeTabs.querySelectorAll('button')) {
    const on = b.dataset.tab === state.bridgeTab;
    b.setAttribute('aria-checked', String(on));
    b.tabIndex = on ? 0 : -1;
  }
  els.bridgeScan.disabled = state.scanning;
  els.bridgeScanText.textContent = state.scanning ? 'Looking for apps on this computer…'
    : state.scanned ? `${found} found, ${missing} not on this computer` : '';
}

// Look for every bridge app on this computer (Program Files, PATH, Applications, ...).
async function scanTools() {
  if (state.scanning) return;
  state.scanning = true;
  renderBridgeTabs();
  try {
    await invoke('scan_tools', {});
    state.scanned = true;
  } catch (e) {
    reportError('Scan for apps', e);
  }
  state.scanning = false;
  await refresh();
}

let drawnTools = '';   // what the list shows now
function renderTools() {
  window.studio.drawConnections?.();
  window.studio.drawFormulas?.();
  const q = state.bridgeFilter.trim().toLowerCase();
  renderBridgeTabs();
  const field = state.discipline;
  // The core reports every log line; most change nothing here.
  const key = JSON.stringify([q, field, state.bridgeTab, state.tools, state.opening]);
  if (key === drawnTools) return;
  drawnTools = key;

  const pool = state.tools.filter((t) => bridgeTabOf(t) === state.bridgeTab);
  const byTier = (tools, options) => TIERS.flatMap(([tier, label]) => {
    const own = tools.filter((t) => toolTier(t.id) === tier);
    return own.length ? [toolGroup(`tier-${tier}`, label, own, { withFields: true, ...options(tier) })] : [];
  });
  let groups;
  if (q) {
    // Filtering searches every bridge, also those on the other tab, grouped by tier.
    groups = byTier(state.tools.filter((t) => t.name.toLowerCase().includes(q) || t.id.includes(q)), () => ({ forceOpen: true }));
  } else if (field === NO_FIELD) {
    // No field: every bridge, grouped by tier.
    groups = byTier(pool, (tier) => ({ defaultOpen: tier === 1 }));
  } else {
    // The active field's bridges first, then everything else by tier (collapsed).
    const mine = pool.filter((t) => toolFields(t.id).includes(field)).sort((a, b) => toolTier(a.id) - toolTier(b.id));
    const rest = pool.filter((t) => !toolFields(t.id).includes(field));
    groups = mine.length ? [toolGroup(`field-${field}`, `For ${disciplineName(field)}`, mine)] : [];
    if (mine.length && rest.length) groups.push(el('h3', { class: 'group-label' }, 'Other bridges'));
    groups.push(...byTier(rest, () => ({ defaultOpen: false })));
  }

  redraw(els.toolList, groups);
  els.bridgeNoMatch.textContent = q ? 'No bridge matches that name.'
    : state.bridgeTab === 'missing' ? 'Every bridge app was found.' : 'No bridge apps found on this computer yet.';
  els.bridgeNoMatch.hidden = groups.length > 0 || !state.tools.length;
  const on = connectedTools().length;
  els.bridgeCount.textContent = `${state.tools.length} bridges, ${on} connected`;
  els.bridgeBadge.hidden = on === 0;
  els.bridgeBadge.textContent = String(on);
}
