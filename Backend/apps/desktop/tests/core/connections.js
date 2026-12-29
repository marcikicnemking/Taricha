// Connections that can really be made, changed and deleted, by the rules of connect.rs. A test can say:
//   M.links     all of them; M.L makes one: M.L('vscode', 'blender', '/A/robot.py')
//   M.sheet     the formulas
//   M.sendFail  this app refuses the formulas
//   M.backFrom  the sheet as it comes back from an app
{
  M.bad = false;
  let n = 0;
  const T = (id, name, o = {}) => ({ ...structuredClone(M.tools[0]), id, name, opens: false, ...o });
  M.tools.push(T('vscode', 'VS Code'), T('python', 'Python', { link: 'program' }));
  const base = f => f.split('/').pop(), ext = f => f.split('.').pop();
  const TAKES = {
    blender: ['py', 'stl', 'obj', 'ply', 'gltf', 'glb', 'fbx', 'usd', 'usda', 'svg'],
    freecad: ['py', 'step', 'stp', 'stl', 'obj'],
    python: ['py'],
    vscode: []
  };
  const model = c => (['blender', 'freecad'].includes(c.from) && ['blender', 'freecad'].includes(c.to)) || (c.from === 'freecad' && c.to === 'solidworks');
  const check = c => {
    const to = c.to;
    if (to === 'solidworks') {
      if (c.from !== 'freecad' || c.file)
        throw 'SolidWorks gets exact shapes, only from FreeCAD and without a file';
      return { kind: 'model', text: 'Taricha writes the parts with their exact shapes into a .step file', needs_unit: false };
    }
    if (!c.file) {
      if (model(c))
        return {
          kind: 'model',
          text: `${to} shows a copy of the parts, in the right size. Change their shape in ${c.from}: the copy follows, and a shape you change on the copy is replaced.`,
          needs_unit: false
        };
      throw 'Choose the file you work on';
    }
    if (!(TAKES[to] || []).includes(ext(c.file)))
      throw `${to} can't use .${ext(c.file)} files`;
    return {
      kind: 'file',
      text: `Each time you save ${base(c.file)}, it runs in ${to}.`,
      needs_unit: ['stl', 'obj'].includes(ext(c.file))
    };
  };
  M.L = (from, to, file = '', o = {}) => ({
    id: 'c' + (++n),
    group: 'g',
    from,
    to,
    file,
    unit: 'mm',
    up: '',
    all: !file,
    state: 'off',
    message: '',
    output: '',
    controls: [],
    moving: false,
    ...o
  });
  M.links = [
    M.L('vscode', 'blender', '/A/robot.py'),
    M.L('blender', 'freecad'),
    M.L('vscode', 'python', '/A/robot.py')
  ];
  M.sheet = 'arm_length = 500 mm\n';
  const was = answerTo;
  answerTo = (c, a) => {
    if (c === 'conn_list')
      return structuredClone(M.links).map(l => {
        let plan = null, problem = null;
        try {
          plan = check(l);
        }
        catch (e) {
          problem = e;
        }
        return { ...l, plan, problem };
      });
    if (c === 'conn_targets')
      return ['blender', 'freecad', 'python', 'solidworks'];
    if (c === 'conn_ways')
      return { parts: model(a), files: TAKES[a.to] || [] };
    if (c === 'conn_check')
      return check(a.connection);
    if (c === 'conn_save') {
      const next = a.connections, ids = next.map(x => x.id).filter(Boolean);
      if (next.length > 12)
        throw 'too many';
      const gs = new Set(M.links.filter(l => ids.includes(l.id)).map(l => l.group)),
        old = M.links.filter(l => gs.has(l.group));
      for (const x of ids)
        if (!old.some(o => o.id === x))
          throw "this connection isn't there any more";
      next.forEach((x, i) => {
        check(x);
        if (next.some((y, j) => j < i && y.from === x.from && y.to === x.to && y.file === x.file))
          throw 'twice';
        if (x.file &&
          next.some(y => y.from === x.to && y.to === x.from && y.file === x.file))
          throw 'both ways';
      });
      const group = old[0]?.group || 'g' + (++n);
      const made = next.map(x => {
        const o = old.find(o => o.id === x.id);
        return o && ['from', 'to', 'file', 'unit', 'up', 'all'].every(k => o[k] === x[k])
          ? o
          : { ...M.L(x.from, x.to, x.file), ...x, id: x.id || 'c' + (++n), group };
      });
      const at = Math.max(0, M.links.findIndex(l => gs.has(l.group)));
      M.links = M.links.filter(l => !gs.has(l.group));
      M.links.splice(at, 0, ...made);
      return structuredClone(made);
    }
    if (c === 'conn_delete') {
      M.links = M.links.filter(l => l.id !== a.id && l.group !== a.id);
      return null;
    }
    if (c === 'conn_start') {
      M.links.find(l => l.id === a.id).state = 'live';
      return null;
    }
    if (c === 'conn_stop') {
      M.links.find(l => l.id === a.id).state = 'off';
      return null;
    }
    if (c === 'formulas_uses')
      return [
        ['blender', true],
        ['freecad', true],
        ['python', false],
        ['vscode', false]
      ].map(([id, live]) => ({ id, live, test: false, file: 'formulas' }));
    if (c === 'formulas_load')
      return M.sheet;
    if (c === 'formulas_work' && !a.sheet.trim())
      return [];
    if (c === 'formulas_send') {
      if (M.sendFail === a.tool_id)
        throw 'the add-on is too old';
      return null;
    }
    if (c === 'formulas_read')
      return { t: 0, text: M.backFrom?.[a.tool_id] || null, tested: [] };
    return was(c, a);
  };
}
