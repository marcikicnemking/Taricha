// Two connections: a file from VS Code to Blender, and parts from Blender to FreeCAD. A test can say:
//   M.backFrom  the sheet as it comes back from an app: { blender: 'arm_length = 600 mm' }
//   M.goneApp   this app was closed
//   M.tested    what the app says each formula comes to
M.bad = false;
{
  const V = (id, from, to, file) => ({
    id,
    from,
    to,
    file,
    unit: 'mm',
    up: '',
    all: !file,
    group: 'g',
    state: 'off',
    message: '',
    output: '',
    controls: [],
    problem: null,
    moving: false,
    plan: { text: 'Each time you save simple_robot.py, it runs in Blender.' }
  });
  const was = answerTo;
  answerTo = (c, a) => {
    if (c === 'conn_list')
      return [V('c1', 'vscode', 'blender', '/A/simple_robot.py'), V('c2', 'blender', 'freecad', '')];
    if (c === 'formulas_uses')
      return [
        ['blender', true],
        ['freecad', true],
        ['vscode', false]
      ].map(([id, live]) => ({ id, live, test: false, file: 'formulas' }));
    if (c === 'formulas_work' && !a.sheet.trim())
      return [];
    if (c === 'formulas_read') {
      if (M.goneApp === a.tool_id)
        throw 'gone';
      M.gone = false;
      return {
        t: 0,
        text: (x => x && x !== a.sheet ? x : null)(M.backFrom?.[a.tool_id]),
        tested: M.tested || []
      };
    }
    return was(c, a);
  };
  M.tools.push({
    ...structuredClone(M.tools[0]),
    id: 'vscode',
    name: 'VS Code',
    connected: true,
    live: true
  });
}
