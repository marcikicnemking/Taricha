// Taricha — UI state, rendering, events, AI chat (plain JS, no build step).
// The Rust core owns the truth: tool state, the activity log and folder listings come
// from Tauri commands. Only non-secret UI preferences (field, provider, model, address,
// open folder, panel layout) are kept in localStorage; the API key goes to the OS
// keychain via set_settings.

/*──────────────────────────────────────────────
  State
──────────────────────────────────────────────*/
const prefs = loadPrefs();
const state = {
  tools: [],               // ToolState from get_tools: { id, name, display_mode, connected, ... }
  discipline: prefs.discipline || 'none',
  settingsSaved: false,    // provider is configured in the core for this session
  keyStore: 'none',        // where the core keeps the key: 'keychain' | 'session' | 'none'
  source: prefs.source === 'online' ? 'online' : 'local',
  scan: null,              // last scan_local_models result, or null before the first scan
  scanningModels: false,
  backendLog: [],          // raw strings from get_activity_log
  localLog: [],            // entries the UI adds itself (AI requests, errors)
  opening: {},             // bridge id -> { busy } | { help } | { error } from Open
  chips: {},               // tool id -> include in AI context (true/false)
  bridgeFilter: '',
  bridgeTab: 'found',      // 'found' (installed or web) or 'missing'
  scanning: false,         // looking for the bridge apps
  scanned: false,
  groupOpen: new Map(),    // bridge group key -> open (true/false), remembered this session
  layout: {
    side: prefs.side === undefined ? 'bridges' : prefs.side,   // 'explorer' | 'bridges' | 'scm' | null
    ai: prefs.ai !== false,
    log: prefs.log !== false,
    panelTab: ['log', 'connections', 'formulas'].includes(prefs.panelTab) ? prefs.panelTab : 'terminal',   // bottom panel tab
    sizes: { sidebar: prefs.sidebarW || 284, assistant: prefs.assistantW || 352, log: prefs.logH || 168 },
  },
  explorer: {
    root: null,            // open folder path
    listings: new Map(),   // path -> { entries } | { error } | 'loading'
    expanded: new Set(),
    selected: null,        // { path, name, size }
    marked: new Set(),     // paths of the rows picked together
    cut: null,             // paths that wait to be pasted elsewhere
  },
};

function loadPrefs() {
  // The places in it name the folder that Taricha had under its first name.
  try { return JSON.parse((localStorage.getItem('studio.prefs') || '{}').replaceAll('.universal-creation-studio', '.taricha')) || {}; } catch { return {}; }
}
function savePrefs(patch) {
  Object.assign(prefs, patch);
  if ('free' in patch || 'plan' in patch) window.studio?.arranged?.();   // for Undo
  try { localStorage.setItem('studio.prefs', JSON.stringify(prefs)); } catch { /* storage unavailable */ }
}

/*──────────────────────────────────────────────
  Tauri bridge
──────────────────────────────────────────────*/
async function invoke(cmd, args) {
  if (!window.__TAURI__) throw new Error('This window is not running inside the Taricha app.');
  return await window.__TAURI__.core.invoke(cmd, args);
}
// Returns a promise that settles once the listener is registered.
function tauriEvent(name, handler) {
  if (window.__TAURI__) return Promise.resolve(window.__TAURI__.event.listen(name, handler));
  return Promise.resolve();
}
const errText = (e) => String(e && e.message ? e.message : e);

/*──────────────────────────────────────────────
  Element refs and helpers
──────────────────────────────────────────────*/
const $ = (id) => document.getElementById(id);
const els = {
  app: $('app'), modelPill: $('modelPill'), fieldSelect: $('fieldSelect'),
  activities: [...document.querySelectorAll('.activity[data-view]')], bridgeBadge: $('bridgeBadge'),
  viewExplorer: $('viewExplorer'), viewBridges: $('viewBridges'), viewScm: $('viewScm'),
  folderForm: $('folderForm'), folderPath: $('folderPath'), explorerUp: $('explorerUp'), explorerRefresh: $('explorerRefresh'),
  explorerError: $('explorerError'), fileTree: $('fileTree'), explorerEmpty: $('explorerEmpty'),
  bridgeFilter: $('bridgeFilter'), bridgeCount: $('bridgeCount'), bridgeNoMatch: $('bridgeNoMatch'),
  bridgeTabs: $('bridgeTabs'), bridgeScan: $('bridgeScan'), bridgeScanText: $('bridgeScanText'),
  toolList: $('toolList'),
  sheets: $('sheets'),
  activityLog: $('activityLog'), panelToggle: $('panelToggle'), panelTabs: [...document.querySelectorAll('.panel-tabs [role=tab]')], terminalPane: $('terminalPane'), logPane: $('logPane'), outputPane: $('outputPane'), connPane: $('connPane'), formulaPane: $('formulaPane'), connNew: $('connNew'), termNew: $('termNew'), termKill: $('termKill'), logEmpty: $('logEmpty'), logClear: $('logClear'),
  aiToggle: $('aiToggle'), sidebarToggle: $('sidebarToggle'),
  keyBadge: $('keyBadge'), providerCard: $('providerCard'), providerSummary: $('providerSummary'), modelSummary: $('modelSummary'),
  settingsForm: $('settingsForm'), aiProvider: $('aiProvider'), aiModel: $('aiModel'), aiBaseUrl: $('aiBaseUrl'), aiApiKey: $('aiApiKey'),
  aiSource: $('aiSource'), localPane: $('localPane'), onlinePane: $('onlinePane'), scanModels: $('scanModels'), scanStatus: $('scanStatus'),
  localList: $('localList'), keyHint: $('keyHint'), loadModels: $('loadModels'), aiModelList: $('aiModelList'),
  addressBox: $('addressBox'), forgetKey: $('forgetKey'),
  contextChips: $('contextChips'), aiMessages: $('aiMessages'), aiEmpty: $('aiEmpty'),
  aiForm: $('aiForm'), aiInput: $('aiInput'), aiSend: $('aiSend'), aiStreamStatus: $('aiStreamStatus'),
  aiAttach: $('aiAttach'), aiThink: $('aiThink'), aiSlow: $('aiSlow'), aiFile: $('aiFile'), aiAttachments: $('aiAttachments'),
  statusTools: $('statusTools'), statusFolder: $('statusFolder'), statusField: $('statusField'), statusText: $('statusText'), statusHub: $('statusHub'),
};

function el(tag, attrs = {}, ...children) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === false || v == null) continue;
    if (k === 'class') node.className = v;
    else if (k === 'style') node.style.cssText = v;
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v);
    else node.setAttribute(k, v === true ? '' : v);
  }
  for (const c of children.flat()) if (c != null) node.append(c);
  return node;
}

// Draw a list again. The keyboard focus stays on the control with the same data-key.
function redraw(box, nodes) {
  const key = box.contains(document.activeElement) ? document.activeElement.dataset.key : null;
  box.replaceChildren(...nodes);
  if (key) [...box.querySelectorAll('[data-key]')].find((n) => n.dataset.key === key)?.focus({ preventScroll: true });
}

function svgIcon(path, className = '') {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('class', className);
  const p = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  p.setAttribute('d', path);
  svg.append(p);
  return svg;
}
const ICON_FOLDER = 'M3 6h6l2 2h10v11H3z';
const ICON_FILE = 'M6 3h8l4 4v14H6z M14 3v4h4';

const isInside = (t) => t.display_mode === 'inside';
const connectedTools = () => state.tools.filter((t) => t.connected);
// "none": no field chosen. Every bridge is listed by tier and no pack rules apply.
const NO_FIELD = 'none';
const disciplineName = (id) => id === NO_FIELD ? 'None' : (DISCIPLINES.find(([k]) => k === id) || [id, id])[1];
const packLabel = (id) => window.studio.packName?.() ? `${window.studio.packName()} skill pack` : id === NO_FIELD ? 'no field' : `${disciplineName(id).toLowerCase()} field`;

function connectionLabel(t) {
  const cs = t.connection_state;
  if (cs && typeof cs === 'object' && cs.Error) return 'error';
  if (cs === 'Connecting') return 'connecting';
  if (t.live) return t.connected ? 'linked' : 'linked, not in use';
  return t.connected ? 'connected' : 'not connected';
}

function formatSize(bytes) {
  if (bytes < 1024) return `${bytes} B`;
  const units = ['KB', 'MB', 'GB', 'TB'];
  let v = bytes / 1024; let i = 0;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v < 10 ? v.toFixed(1) : Math.round(v)} ${units[i]}`;
}

let statusTimer = null;
function showStatus(text, isError = false) {
  els.statusText.textContent = text;
  els.statusText.classList.toggle('is-error', isError);
  clearTimeout(statusTimer);
  statusTimer = setTimeout(() => { els.statusText.textContent = ''; }, 6000);
}

function reportError(context, err) {
  const message = errText(err);
  showStatus(`${context}: ${message}`, true);
  addLocalLog('Taricha', context, `error: ${message}`);
}

/*──────────────────────────────────────────────
  Layout: side panel, AI panel, log panel
──────────────────────────────────────────────*/
function renderLayout() {
  const { side, ai, log } = state.layout;
  els.app.classList.toggle('no-sidebar', !side);
  els.app.classList.toggle('no-assistant', !ai);
  els.app.classList.toggle('no-log', !log);
  els.viewExplorer.hidden = side !== 'explorer';
  els.viewBridges.hidden = side !== 'bridges';
  els.viewScm.hidden = side !== 'scm';
  for (const b of els.activities) b.setAttribute('aria-pressed', String(b.dataset.view === side));
  els.aiToggle.setAttribute('aria-expanded', String(ai));
  els.panelToggle.setAttribute('aria-expanded', String(log));
  els.panelToggle.setAttribute('aria-label', log ? 'Hide terminal and activity log' : 'Show terminal and activity log');
  const tab = state.layout.panelTab;
  for (const t of els.panelTabs) t.setAttribute('aria-selected', String(t.dataset.tab === tab));
  els.terminalPane.hidden = tab !== 'terminal';
  els.outputPane.hidden = tab !== 'output';
  els.logPane.hidden = tab !== 'log';
  els.formulaPane.hidden = tab !== 'formulas';
  els.connPane.hidden = els.connNew.hidden = tab !== 'connections';
  els.logClear.hidden = tab !== 'log';
  els.termNew.hidden = els.termKill.hidden = tab !== 'terminal';
  els.aiToggle.setAttribute('aria-label', ai ? 'Collapse AI assistant' : 'Expand AI assistant');
  els.sidebarToggle.setAttribute('aria-expanded', String(Boolean(side)));
  els.sidebarToggle.setAttribute('aria-label', side ? 'Collapse side panel' : 'Expand side panel');
  applySizes();
}

/*──────────────────────────────────────────────
  Panel sizes (dragged in main.js, clamped here)
──────────────────────────────────────────────*/
const SIZE_DEFAULT = { sidebar: 284, assistant: 352, log: 168 };
const SIZE_MIN = { sidebar: 180, assistant: 260, log: 80 };
const SIZE_PREF = { sidebar: 'sidebarW', assistant: 'assistantW', log: 'logH' };
const STAGE_MIN_W = 320;
const GAP = 6;   // --gap in style.css
const STAGE_MIN_H = 140;

// Largest size a panel can take while the workspace keeps its minimum room.
function sizeMax(name) {
  const { side, ai, sizes } = state.layout;
  if (name === 'log') {
    const stage = document.getElementById('stage');
    return Math.max(SIZE_MIN.log, (stage ? stage.clientHeight : window.innerHeight) - STAGE_MIN_H - GAP);
  }
  const rail = 44;
  const other = name === 'sidebar' ? (ai && window.innerWidth > 820 ? sizes.assistant : 0) : (side ? sizes.sidebar : 0);
  const cap = name === 'sidebar' ? 600 : 760;
  return Math.max(SIZE_MIN[name], Math.min(cap, window.innerWidth - rail - other - STAGE_MIN_W - 3 * GAP));
}

const clampSize = (name, px) => Math.round(Math.min(sizeMax(name), Math.max(SIZE_MIN[name], px)));

function applySizes() {
  // Measured first, then written: a measurement in between lays the page out again.
  const all = [...document.querySelectorAll('.resizer[data-panel]')].map((handle) => {
    const name = handle.dataset.panel;
    return { handle, name, max: Math.round(sizeMax(name)), now: clampSize(name, state.layout.sizes[name]) };
  });
  for (const { handle, name, max, now } of all) {
    els.app.style.setProperty(name === 'log' ? '--log-h' : `--${name}-w`, `${now}px`);
    handle.setAttribute('aria-valuemin', String(SIZE_MIN[name]));
    handle.setAttribute('aria-valuemax', String(max));
    handle.setAttribute('aria-valuenow', String(now));
  }
}

// save=false while dragging (cheap); save=true when the drag ends.
function setPanelSize(name, px, save = true) {
  state.layout.sizes[name] = clampSize(name, px);
  applySizes();
  if (save) savePrefs({ [SIZE_PREF[name]]: state.layout.sizes[name] });
}
const resetPanelSize = (name) => setPanelSize(name, SIZE_DEFAULT[name]);
window.addEventListener('resize', applySizes);

// Clicking the active view's icon hides the side panel, like VS Code.
function setSideView(view, { toggle = false } = {}) {
  state.layout.side = toggle && state.layout.side === view ? null : view;
  savePrefs({ side: state.layout.side });
  renderLayout();
  if (state.layout.side === 'explorer' && !state.explorer.root) startExplorer();
  if (state.layout.side) document.dispatchEvent(new CustomEvent('studio:side', { detail: state.layout.side }));
}

function setPanel(name, on) {
  state.layout[name] = on;
  savePrefs({ [name]: on });
  renderLayout();
  if (name === 'log' && on) document.dispatchEvent(new CustomEvent('studio:panel-tab', { detail: state.layout.panelTab }));
}
const togglePanel = (name) => setPanel(name, !state.layout[name]);

// Bottom panel: show a tab ('terminal' | 'output' | 'log'), opening the panel if hidden.
function setPanelTab(tab) {
  state.layout.panelTab = tab;
  state.layout.log = true;
  savePrefs({ panelTab: tab, log: true });
  renderLayout();
  document.dispatchEvent(new CustomEvent('studio:panel-tab', { detail: tab }));
}

/*──────────────────────────────────────────────
  Activity log, chips, provider, status
──────────────────────────────────────────────*/
function parseLogEntry(raw) {
  const parts = String(raw).split('\t');
  if (parts.length === 4 && /^\d+$/.test(parts[0])) {
    return { time: Number(parts[0]), tool: parts[1], action: parts[2], result: parts[3] };
  }
  return { time: 0, tool: '', action: String(raw), result: '' };
}

let drawnLog = '';
function renderLog() {
  const entries = [...state.backendLog.map(parseLogEntry), ...state.localLog]
    .sort((a, b) => b.time - a.time)
    .slice(0, 100);
  const key = JSON.stringify(entries);
  if (key === drawnLog) return;
  drawnLog = key;
  els.logEmpty.hidden = entries.length > 0;
  els.activityLog.replaceChildren(...entries.map((e) => {
    const kind = e.result.startsWith('error') ? 'is-err' : e.result.startsWith('waiting') ? 'is-wait' : 'is-ok';
    const time = e.time ? new Date(e.time).toLocaleTimeString([], { hour12: false }) : '';
    return el('li', {},
      el('span', { class: 'log-time' }, time),
      el('span', {}, e.tool),
      el('span', { class: 'log-action', title: e.action }, e.action),
      el('span', { class: `log-result ${kind}` }, e.result));
  }));
}

function addLocalLog(tool, action, result) {
  state.localLog.push({ time: Date.now(), tool, action, result });
  if (state.localLog.length > 100) state.localLog.shift();
  renderLog();
}

// Is the app open? An app without a live link in its own window can't tell:
// its chip stays until the user closes it.
const isUp = (t) => t.live || (t.display_mode === 'inside' ? sheetsOf(t.id).some(isOpen) : t.link !== 'live' && t.id in state.chips);
function renderChips() {
  rememberOpen();
  for (const t of connectedTools()) if (t.live && !(t.id in state.chips)) state.chips[t.id] = true;
  redraw(els.contextChips, contextTools().map((t) => el('button', {
    type: 'button', class: 'chip', 'data-key': t.id, 'aria-label': `${t.name}: ${t.display_mode}. Don't tell the AI about it`,
    title: `Don't tell the AI about ${t.name}. Open in Bridges brings it back.`,
    onclick: () => { state.chips[t.id] = false; renderChips(); els.aiInput.focus(); },
  }, `${t.name}: ${t.display_mode}`, el('span', { 'aria-hidden': 'true' }, '×'))));
}

function renderProvider() {
  const info = providerInfo(prefs.provider);
  const where = prefs.serverName || info.label;
  els.providerSummary.textContent = state.settingsSaved ? where : 'not set';
  els.modelSummary.textContent = state.settingsSaved ? (prefs.model || 'not set') : 'not set';

  if (!state.settingsSaved) {
    els.modelPill.textContent = 'No model set';
    els.modelPill.classList.remove('is-on');
  } else {
    els.modelPill.textContent = `${info.local ? 'Local' : 'Online'} model: ${prefs.model}`;
    els.modelPill.classList.add('is-on');
  }

  const badge = !state.settingsSaved
    ? (prefs.model && !info.local ? 'Key needed' : 'Not set up')
    : info.local ? 'Local' : ({ keychain: 'Key in keychain', session: 'Key kept until you close the app' })[state.keyStore] || 'No key';
  // Only a local server can be told to skip the thinking.
  els.aiThink.hidden = !info.local;
  els.aiThink.setAttribute('aria-pressed', String(!!prefs.think));
  els.keyBadge.textContent = badge;
  els.keyBadge.classList.toggle('is-on', state.settingsSaved);
  // While a reply streams, Send becomes Stop.
  renderSendButton();
}

function renderStatus() {
  const n = connectedTools().length;
  els.statusTools.textContent = n === 0 ? 'No tools connected' : n === 1 ? `${connectedTools()[0].name} connected` : `${n} tools connected`;
  const h = state.hub;
  if (els.statusHub && h) {
    const live = (h.live || []).length;
    els.statusHub.textContent = !h.running ? 'Bridge hub: off'
      : `Bridge hub: ${h.addr}${live ? `, ${live} linked` : ''}`;
    els.statusHub.title = h.running ? 'Tool add-ons connect here while Taricha is open' : (h.error || 'The bridge hub has not started');
    els.statusHub.classList.toggle('is-error', !h.running && !!h.error);
  }
}

function renderAll() {
  renderTools();
  renderSheets();
  renderChips();
  renderStatus();
  renderLog();
}

/*──────────────────────────────────────────────
  Data from the core
──────────────────────────────────────────────*/
// One look at a time: an older answer must not replace a newer one, and a
// burst of events needs only one more look.
let looking = null, lookAgain = null;
function refresh() {
  if (!looking) return looking = readCore().finally(() => { looking = null; });
  const again = () => { lookAgain = null; return refresh(); };
  return lookAgain ||= looking.then(again, again);
}
async function readCore() {
  try {
    const [tools, log, hub] = await Promise.all([
      invoke('get_tools', {}), invoke('get_activity_log', {}), invoke('hub_status', {}).catch(() => null),
    ]);
    state.hub = hub;
    state.tools = tools;
    state.backendLog = log;
    for (const t of tools) if (t.live) delete state.opening[t.id];
  } catch (e) {
    showStatus(errText(e), true);
  }
  renderAll();
}

async function toggleConnection(t) {
  try {
    await invoke(t.connected ? 'disconnect_tool' : 'connect_tool', { tool_id: t.id });
    remember([t.id], !t.connected);
    if (!t.connected && t.opens) invoke('warm_screens').catch(() => {});
    if (t.connected) delete state.opening[t.id];
    else state.chips[t.id] = true;   // the user picked this app: share it with the AI
  } catch (e) {
    reportError(`${t.connected ? 'Disconnect' : 'Connect'} ${t.name}`, e);
  }
  await refresh();
}

async function disconnectAll() {
  const on = connectedTools();
  remember(on.map((t) => t.id), false);
  for (const t of on) {
    try { await invoke('disconnect_tool', { tool_id: t.id }); } catch (e) { reportError(`Disconnect ${t.name}`, e); }
  }
  await refresh();
  if (on.length) showStatus(`Disconnected ${on.length} tool${on.length > 1 ? 's' : ''}`);
}

async function setToolMode(toolId, mode) {
  try {
    await invoke('set_display_mode', { tool_id: toolId, mode });
    const kept = insideBefore();
    if (mode === 'inside') kept.add(toolId); else kept.delete(toolId);
    for (const s of sheetsOf(toolId)) if (s.resting) s.closed = s.resting = false;
    savePrefs({ inside: [...kept] });
  } catch (e) {
    reportError(`Set ${toolName(toolId)} to ${mode}`, e);
  }
  await refresh();
}

async function clearLog() {
  try { await invoke('clear_activity_log', {}); } catch (e) { reportError('Clear log', e); }
  state.localLog = [];
  await refresh();
}

/*──────────────────────────────────────────────
  Events from the core
──────────────────────────────────────────────*/
tauriEvent('window-dropped', (e) => askInside(e.payload));
tauriEvent('screens-changed', () => { if (sheetsById.size) placeLoop(); });
for (const name of ['tool-connected', 'tool-disconnected', 'tool-state-changed', 'activity-logged']) {
  tauriEvent(name, () => refresh());
}
