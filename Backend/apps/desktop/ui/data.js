// Taricha: the lists the page works with: bridges, fields and AI providers.

/*──────────────────────────────────────────────
  Static data
──────────────────────────────────────────────*/
// The four adapter tiers in Backend/bridges/.
const TIERS = [
  [1, 'Design apps'],
  [2, 'Simulation and physics'],
  [3, 'Domain tools'],
  [4, 'Proprietary, file-based'],
  [5, 'Python for coding'],
];

// Tier and link type for every bridge adapter, keyed by the id the core uses.
const TOOL_META = {
  blender: [1, 'plugin'], freecad: [1, 'plugin'], kicad: [1, 'plugin'], vscode: [1, 'extension'],
  figma: [1, 'image file'], inkscape: [1, 'command line'], godot: [1, 'command line'], 'kdenlive-otio': [1, 'timeline file'],
  ros2: [2, 'command line'], openfoam: [2, 'command line'], calculix: [2, 'command line'], su2: [2, 'command line'],
  ngspice: [2, 'command line'], qgis: [2, 'plugin'], penpot: [2, 'project file'], krita: [2, 'plugin'],
  scribus: [2, 'document file'], ardour: [2, 'session file'], seamly2d: [2, 'pattern file'],
  dwsim: [3, 'command line'], pypsa: [3, 'library'], openmc: [3, 'library'], openmodelica: [3, 'command line'],
  lammps: [3, 'command line'], natron: [3, 'project file'], lmms: [3, 'project file'], o3de: [3, 'project file'],
  bevy: [3, 'project file'],
  solidworks: [4, 'file only'], fusion360: [4, 'file only'], autocad: [4, 'file only'], altium: [4, 'file only'],
  matlab: [4, 'file only'], 'figma-file': [4, 'file only'], resolve: [4, 'file only'], clo3d: [4, 'file only'],
  illustrator: [4, 'file only'], maya: [4, 'file only'], revit: [4, 'file only'],
  gimp: [1, 'image file'], librecad: [1, 'drawing file'], qcad: [1, 'drawing file'], solvespace: [1, 'command line'],
  openscad: [1, 'command line'], librepcb: [1, 'command line'], 'horizon-eda': [1, 'project file'],
  shotcut: [1, 'project file'], audacity: [1, 'audio file'], musescore: [1, 'score file'],
  valentina: [1, 'pattern file'], avogadro: [1, 'molecule file'],
  'code-aster': [2, 'command line'], opensees: [2, 'command line'], 'qucs-s': [2, 'schematic file'],
  octave: [2, 'command line'], scilab: [2, 'command line'], prusaslicer: [2, 'command line'], cura: [2, 'print file'],
  cantera: [3, 'library'], sam: [3, 'library'],
  python: [5, 'command line'], jupyter: [5, 'library'], numpy: [5, 'library'], scipy: [5, 'library'],
  pandas: [5, 'library'], matplotlib: [5, 'library'], sympy: [5, 'library'], 'scikit-learn': [5, 'library'],
  pytorch: [5, 'library'], opencv: [5, 'library'], networkx: [5, 'library'], cadquery: [5, 'library'],
  ifcopenshell: [5, 'library'], pytest: [5, 'library'],
};
// Free apps that can stand in for each paid one, so every field has a free option.
const FREE_OPTIONS = {
  solidworks: ['freecad', 'solvespace', 'openscad', 'cadquery'],
  fusion360: ['freecad', 'solvespace', 'openscad', 'cadquery'],
  autocad: ['librecad', 'qcad', 'freecad'],
  revit: ['blender', 'freecad', 'ifcopenshell'],
  altium: ['kicad', 'librepcb', 'horizon-eda'],
  matlab: ['octave', 'scilab', 'jupyter'],
  'figma-file': ['penpot'],
  illustrator: ['inkscape'],
  maya: ['blender'],
  resolve: ['kdenlive-otio', 'shotcut', 'natron'],
  clo3d: ['seamly2d', 'valentina', 'blender'],
};
// Which fields each bridge serves. Skill packs are apart from this: see formulas.js. The Bridges panel lists the
// active field's bridges first; every other bridge shows its fields.
const TOOL_FIELDS = {
  blender: ['3d-animation', 'game-design', 'architecture', 'industrial', 'video'],
  freecad: ['mechanical', 'structural', 'architecture', 'civil', 'industrial'],
  kicad: ['electrical'],
  vscode: ['software', 'systems', 'game-design'],
  figma: ['ui-ux', 'print'],
  inkscape: ['print', 'ui-ux', 'fashion-textile'],
  godot: ['game-design', 'software'],
  'kdenlive-otio': ['video', 'sound'],
  ros2: ['systems', 'software', 'mechanical', 'electrical'],
  openfoam: ['mechanical', 'chemical', 'energy', 'civil'],
  calculix: ['mechanical', 'structural', 'civil'],
  su2: ['mechanical', 'energy'],
  ngspice: ['electrical'],
  qgis: ['civil', 'energy', 'architecture'],
  penpot: ['ui-ux'],
  krita: ['3d-animation', 'game-design', 'print'],
  scribus: ['print'],
  ardour: ['sound', 'video'],
  seamly2d: ['fashion-textile'],
  dwsim: ['chemical', 'energy'],
  pypsa: ['energy', 'electrical'],
  openmc: ['energy'],
  openmodelica: ['systems', 'mechanical', 'electrical', 'energy'],
  lammps: ['chemical'],
  natron: ['video', '3d-animation'],
  lmms: ['sound', 'game-design'],
  o3de: ['game-design', '3d-animation'],
  bevy: ['game-design', 'software'],
  solidworks: ['mechanical', 'industrial'],
  fusion360: ['mechanical', 'industrial'],
  autocad: ['architecture', 'civil', 'structural', 'mechanical'],
  altium: ['electrical'],
  matlab: ['systems', 'electrical', 'mechanical', 'energy', 'software'],
  'figma-file': ['ui-ux'],
  resolve: ['video', 'sound'],
  clo3d: ['fashion-textile'],
  illustrator: ['print', 'ui-ux', 'fashion-textile'],
  maya: ['3d-animation', 'game-design', 'video'],
  revit: ['architecture', 'structural', 'civil'],
  gimp: ['print', 'ui-ux', 'game-design', '3d-animation'],
  librecad: ['architecture', 'civil', 'mechanical', 'structural'],
  qcad: ['architecture', 'civil', 'mechanical', 'structural'],
  solvespace: ['mechanical', 'industrial'],
  openscad: ['mechanical', 'industrial', 'software'],
  librepcb: ['electrical'],
  'horizon-eda': ['electrical'],
  shotcut: ['video', 'sound'],
  audacity: ['sound', 'video'],
  musescore: ['sound'],
  valentina: ['fashion-textile'],
  avogadro: ['chemical'],
  'code-aster': ['structural', 'mechanical', 'civil'],
  opensees: ['structural', 'civil'],
  'qucs-s': ['electrical'],
  octave: ['systems', 'electrical', 'mechanical', 'energy', 'software'],
  scilab: ['systems', 'mechanical', 'electrical'],
  prusaslicer: ['industrial', 'mechanical'],
  cura: ['industrial', 'mechanical'],
  cantera: ['chemical', 'energy'],
  sam: ['energy'],
  python: ['software', 'systems'],
  jupyter: ['software', 'systems', 'energy', 'chemical'],
  numpy: ['software', 'systems', 'mechanical', 'electrical', 'energy', 'chemical'],
  scipy: ['software', 'systems', 'mechanical', 'electrical', 'energy', 'chemical'],
  pandas: ['software', 'systems', 'energy'],
  matplotlib: ['software', 'systems', 'energy', 'chemical'],
  sympy: ['software', 'mechanical', 'electrical', 'systems'],
  'scikit-learn': ['software', 'systems'],
  pytorch: ['software', 'game-design'],
  opencv: ['software', 'video', 'systems'],
  networkx: ['software', 'systems', 'energy', 'civil'],
  cadquery: ['mechanical', 'industrial', 'software'],
  ifcopenshell: ['architecture', 'structural', 'civil', 'software'],
  pytest: ['software'],
};
const toolFields = (id) => TOOL_FIELDS[id] || [];
const toolTier = (id) => (TOOL_META[id] || [1])[0];
const toolLink = (id) => (TOOL_META[id] || [0, 'bridge'])[1];

// Skill packs in Backend/packs/ (id, name, short code).
const DISCIPLINES = [
  ['mechanical', 'Mechanical', 'ME'], ['electrical', 'Electrical', 'EL'], ['civil', 'Civil', 'CV'],
  ['structural', 'Structural', 'ST'], ['architecture', 'Architecture', 'AR'], ['chemical', 'Chemical', 'CH'],
  ['energy', 'Energy', 'EN'], ['industrial', 'Industrial', 'IN'], ['systems', 'Systems', 'SY'],
  ['software', 'Software', 'SW'], ['ui-ux', 'UI and UX', 'UX'], ['game-design', 'Game design', 'GD'],
  ['3d-animation', '3D animation', '3D'], ['video', 'Video', 'VI'], ['sound', 'Sound', 'SO'],
  ['print', 'Print', 'PR'], ['fashion-textile', 'Fashion and textile', 'FT'],
];

// Every provider is reached through its OpenAI-compatible endpoint.
// keyPrefix lets a pasted key pick its provider; the more specific prefixes come first.
const PROVIDERS = {
  local: { label: 'Local server', base: 'http://localhost:11434/v1', local: true },
  openai: { label: 'OpenAI', base: 'https://api.openai.com/v1', keyPrefix: ['sk-proj-', 'sk-'] },
  anthropic: { label: 'Anthropic (Claude)', base: 'https://api.anthropic.com/v1', keyPrefix: ['sk-ant-'] },
  gemini: { label: 'Google Gemini', base: 'https://generativelanguage.googleapis.com/v1beta/openai', keyPrefix: ['AIza'] },
  openrouter: { label: 'OpenRouter', base: 'https://openrouter.ai/api/v1', keyPrefix: ['sk-or-'] },
  groq: { label: 'Groq', base: 'https://api.groq.com/openai/v1', keyPrefix: ['gsk_'] },
  mistral: { label: 'Mistral', base: 'https://api.mistral.ai/v1' },
  deepseek: { label: 'DeepSeek', base: 'https://api.deepseek.com/v1' },
  xai: { label: 'xAI (Grok)', base: 'https://api.x.ai/v1', keyPrefix: ['xai-'] },
  nvidia: { label: 'NVIDIA', base: 'https://integrate.api.nvidia.com/v1', keyPrefix: ['nvapi-'] },
  custom: { label: 'Other OpenAI-compatible', base: '' },
};
const KEY_ORDER = ['anthropic', 'openrouter', 'groq', 'nvidia', 'xai', 'gemini', 'openai'];

// Guess the provider from a pasted key, or null.
function providerForKey(key) {
  const k = key.trim();
  return KEY_ORDER.find((id) => PROVIDERS[id].keyPrefix.some((p) => k.startsWith(p))) || null;
}
const providerInfo = (id) => PROVIDERS[id] || PROVIDERS.custom;
