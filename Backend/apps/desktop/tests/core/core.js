// The stand-in for the Rust core. The page asks it through `invoke`, as it asks the real one, and it answers
// from what is written here. A test changes these to say what happens on the pretended computer:
//   M      what there is: the apps (M.tools), files, sessions, and how long an answer takes
//   H      the answer to each command; H.some_command = () => … replaces one
//   calls  everything the page asked, as [command, its arguments]
//   fire   an event from the core: fire('tool-state-changed')

// Mistakes that nothing in the page caught. They count as failed checks.
window.errs = [];
addEventListener('error', (e) => {
  // Not a mistake: Chrome says this when a size changed again while it was telling about the first change.
  if (e.message.startsWith('ResizeObserver loop')) return;
  errs.push(`ERR ${e.message} ${(e.filename || '').split('/').pop()}:${e.lineno}`);
});
addEventListener('unhandledrejection', (e) => errs.push(`REJ ${e.reason?.stack || e.reason}`));

const wait = (ms) => new Promise((done) => setTimeout(done, ms));

const T = (id, name, more = {}) => ({
  id,
  name,
  connection_state: 'Disconnected',
  version: null,
  display_mode: 'outside',
  connected: false,
  link: 'files',
  opens: true,
  live: false,
  detail: null,
  found: 'installed',
  found_at: null,
  ...more,
});

window.M = {
  tools: [
    T('blender', 'Blender', { link: 'live' }),
    T('freecad', 'FreeCAD', { link: 'live' }),
    T('kicad', 'KiCad'),
    T('solidworks', 'SolidWorks', { found: 'missing' }),
  ],
  log: ['1700000000000\ta\tb\tok'],
  terms: 0, // how many terminals were opened
  scanDelay: 300, // milliseconds
  customDelay: 0,
  items: [
    { id: 's1', name: 'Skill One', kind: 'skill', description: 'd', source: 'Studio', size: 10 },
    { id: 'r1', name: 'Rule', kind: 'instructions', description: '', source: 'Project', size: 10 },
    { id: 'p1', name: 'Fix it', kind: 'prompt', description: '', source: 'Studio', size: 10 },
  ],
};
const toolOf = (a) => M.tools.find((tool) => tool.id === a.tool_id);

// What `run_file` answers after a run that went well.
const RAN = {
  tool: 'studio',
  command: 'x',
  folder: '/A',
  ok: true,
  outcome: 'finished',
  exit_code: 0,
  stdout: '',
  stderr: '',
  seconds: 0,
  made: null,
  files: [],
};

const H = {
  // apps
  get_tools: () => structuredClone(M.tools),
  scan_tools: async () => { await wait(M.scanDelay || 0); },
  connect_tool: (a) => { toolOf(a).connected = true; },
  disconnect_tool: (a) => { toolOf(a).connected = false; },
  set_display_mode: (a) => { toolOf(a).display_mode = a.mode; },
  hub_status: () => ({ addr: 'x', running: true, live: [] }),
  get_activity_log: () => [...M.log],
  conn_list: () => [],
  conn_targets: () => ['blender', 'freecad'],

  // windows of apps: this computer can't show them inside (see windows.js)
  windows_supported: () => false,
  outside_windows: () => [],
  place_tools: (a) => a.places.map(() => 'ok'),
  tool_icon: () => null,

  // files
  home_dir: () => '/home',
  list_dir: async (a) => {
    await wait(M.dirDelay?.[a.path] || 0);
    return [
      { name: 'sub', path: `${a.path}/sub`, is_dir: true, size: 0 },
      { name: 'a.txt', path: `${a.path}/a.txt`, is_dir: false, size: 10 },
      { name: 'b.txt', path: `${a.path}/b.txt`, is_dir: false, size: 10 },
    ];
  },
  file_info: () => ({
    summary: null,
    runs: [{ id: 'x', tool: 'python', verb: 'Run', program: '/p' }],
    opens_in: 'App',
  }),
  text_open: () => ({ text: '', stamp: 's0' }),
  term_open: async () => {
    await wait(M.termDelay || 0);
    return { id: ++M.terms, shell: '/bin/bash' };
  },

  // source control
  scm_status: () => M.repo ?? null,
  scm_log: () => [],
  scm_diff: () => ({ diff: M.diff, binary: false }),

  // the AI panel
  set_settings: () => 'keychain',
  key_status: () => 'keychain',
  scan_local_models: () => ({
    servers: [{ name: 'Ollama', base_url: 'http://l/v1', models: ['m1', 'm2'] }],
    installed: [],
  }),
  chat_stream: () => null,
  chat_cancel: () => null,
  chat_list: () => M.chats || [],
  chat_read: () => M.chat,
  chat_save: (a) => { (M.saved ||= []).push(a.chat); },
  custom_list: async () => {
    await wait(M.customDelay);
    return { items: M.items, plugins: [{ id: 'pl', name: 'Plug', description: 'x' }], at: Date.now() / 1000 };
  },
  custom_read: (a) => {
    if (M.readFail) throw 'nope';
    return `BODY ${a.id}`;
  },
};

window.calls = [];
const listeners = {};
window.fire = (event, payload) => (listeners[event] || []).forEach((listener) => listener({ payload }));
window.__TAURI__ = {
  core: {
    invoke: async (command, args) => {
      calls.push([command, args]);
      return H[command] ? await H[command](args || {}) : null;
    },
  },
  event: { listen: async (event, listener) => { (listeners[event] ||= []).push(listener); } },
};

// What the user chose the last time.
localStorage.setItem('studio.prefs', JSON.stringify({
  provider: 'openai',
  model: 'gpt-4o',
  baseUrl: 'http://x/v1',
  source: 'local',
  panelTab: 'log',
  discipline: 'none',
  customOn: ['s1'],
  folder: '/A',
}));
