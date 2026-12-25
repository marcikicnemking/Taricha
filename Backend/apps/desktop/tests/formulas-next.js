// What to do next in an app after Send or Save file, and Try an example.
test(async () => {
  const see = s => q(s).offsetParent !== null,
    N = () => q('#formulaNext').innerText,
    Say = () => q('#formulaSays').textContent,
    cnt = c => calls.filter(x => x[0] === c).length;
  const was = __TAURI__.core.invoke;
  __TAURI__.core.invoke = async (c, a) => {
    if (c === 'formulas_send') {
      calls.push([c, a]);
      return { place: 'Formulas', names: [['arm_length', 'arm_length'], ['reach', 'reach_']] };
    }
    if (c === 'formulas_example') {
      calls.push([c, a]);
      if (M.exFail)
        throw 'old add-on';
      return null;
    }
    if (c === 'path_text')
      return 'C:\\Users\\me\\My work\\formulas-octave.m'.replace('octave.m', M.ending || 'octave.m');
    if (c === 'formulas_write') {
      calls.push([c, a]);
      return '/mnt/c/x';
    }
    if (c === 'formulas_uses') {
      const u = await was(c, a);
      for (const id of ['python', 'openscad', 'scilab', 'matlab', 'opensees', 'lammps', 'autocad', 'qgis'])
        if (!u.some(x => x.id === id))
          u.push({ ...u.find(x => !x.live), id });
      return u;
    }
    return was(c, a);
  };
  const pick = v => { q('#formulaApp').value = v; q('#formulaApp').dispatchEvent(new Event('change')); };
  await wait(600);
  M.bad = false;
  studio.setPanelTab('formulas');
  await wait(200);
  q('#formulaTry').click();
  await wait(400);
  ok(
    'no app: lines, and says what to open',
    /box_length = 400 mm/.test(q('#formulaSheet').value) &&
    /open Blender or FreeCAD/.test(Say()) &&
    !cnt('formulas_example') &&
    !cnt('formulas_send'),
    Say()
  );
  ok('no next step yet', !see('#formulaNext'));
  const b = M.tools.find(t => t.id === 'blender');
  b.connected = b.live = true;
  await studio.refresh();
  q('#formulaSheet').value = q('#formulaSheet').value.replace('400', '700');
  q('#formulaSheet').dispatchEvent(new Event('input'));
  await wait(300);
  q('#formulaTry').click();
  await wait(500);
  ok(
    'sent, then the box',
    cnt('formulas_send') === 1 && cnt('formulas_example') === 1 && /There is a box in Blender/.test(Say()),
    Say()
  );
  ok(
    'its number is selected',
    document.activeElement === q('#formulaSheet') &&
    q('#formulaSheet').value.slice(
      q('#formulaSheet').selectionStart,
      q('#formulaSheet').selectionEnd
    ) === '700'
  );
  ok(
    'own number stays, once',
    /700/.test(q('#formulaSheet').value) && q('#formulaSheet').value.split('box_length =').length === 2
  );
  ok(
    'next step in Blender',
    see('#formulaNext') &&
    /Next, in Blender/.test(N()) &&
    /Copy as New Driver/.test(N()) &&
    /Paste Driver/.test(N()) &&
    !see('#formulaNextCopy'),
    N()
  );
  q('#formulaNextName').value = 'reach';
  q('#formulaNextName').dispatchEvent(new Event('change'));
  ok('the name it has there', /Right-click the number of reach_/.test(N()), N());
  await wait(400);
  const l2 = q('#formulaNextSteps li');
  await wait(500);
  ok('not drawn over and over', l2 === q('#formulaNextSteps li'));
  ok('in few words', /they are on the object Formulas/.test(studio.formulas.use('blender')));
  M.exFail = true;
  q('#formulaTry').click();
  await wait(400);
  ok('an error is said', /old add-on/.test(Say()), Say());
  M.exFail = false;
  q('#formulaSend').click();
  await wait(200);
  ok('Stop: gone', !see('#formulaNext'));
  {
    const fc = M.tools.find(t => t.id === 'freecad');
    fc.connected = fc.live = true;
    await studio.refresh();
    M.ang = true;
    pick('freecad');
    q('#formulaSheet').dispatchEvent(new Event('input'));
    await wait(300);
    q('#formulaSend').click();
    await wait(400);
    const at = n => {
      q('#formulaNextName').value = n;
      q('#formulaNextName').dispatchEvent(new Event('change'));
      return q('#formulaNextText').textContent;
    };
    ok('FreeCAD: a length as it is', /^\w+\.arm_length\w*$/.test(at('arm_length')), at('arm_length'));
    ok('FreeCAD: an angle in radians', /^\w+\.reach\w* \* 1 rad$/.test(at('reach')), at('reach'));
    ok('FreeCAD: click OK', /click OK/.test(N()));
    q('#formulaSend').click();
    await wait(200);
    M.ang = false;
    fc.connected = fc.live = false;
    await studio.refresh();
    pick('blender');
    await wait(100);
  }
  pick('octave');
  q('#formulaFile').click();
  await wait(300);
  ok('file: step', /Next, in/.test(N()) && !see('#formulaNextName'), N());
  M.ending = 'kicad.py';
  pick('kicad');
  ok('only for the app it is for', !see('#formulaNext'));
  q('#formulaFile').click();
  await wait(300);
  ok(
    'code with a path Windows takes',
    q('#formulaNextText').textContent === 'exec(open("C:/Users/me/My work/formulas-kicad.py").read())',
    q('#formulaNextText').textContent
  );
  for (const [id, e, u] of [
    ['python', 'python.py', /metres.*1000/s],
    ['openscad', 'openscad.scad', /millimetres and degrees/],
    ['scilab', 'scilab.sce', /%pi/],
    ['matlab', 'matlab.m', /metres/],
    ['opensees', 'opensees.tcl', /metres/],
    ['lammps', 'lammps.lmp', /units si/],
    ['autocad', 'autocad.lsp', /millimetres/]
  ]) {
    M.ending = e;
    pick(id);
    if (q('#formulaApp').value !== id) {
      ok('in the list ' + id, false);
      continue;
    }
    q('#formulaFile').click();
    await wait(200);
    ok('units said for ' + id, u.test(N()), N());
  }
  M.ending = 'openscad.scad';
  M.bad = true;
  q('#formulaSheet').dispatchEvent(new Event('input'));
  await wait(300);
  const n = cnt('formulas_example');
  q('#formulaTry').click();
  await wait(400);
  ok('a mistake first', /Correct the mistake in line 2/.test(Say()) && cnt('formulas_example') === n, Say());
});
