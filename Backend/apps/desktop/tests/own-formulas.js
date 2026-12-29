// Send the formulas in an app: from the app into the sheet, along the line and back.
test(async () => {
  const D = () => q('#connDetail').textContent, Sh = () => q('#formulaSheet').value;
  const box = t => qa('#connDetail label').find(l => l.offsetParent && l.textContent === t)?.querySelector('input');
  const line = async (t) => {
    const g = qa('#connMap .map-line').find(g => g.getAttribute('aria-label').startsWith(t));
    g.focus();
    g.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await wait(80);
  };
  const btn = t => qa('#connDetail button').find(b => b.offsetParent && b.textContent === t);
  const sent = id => calls.filter(x => x[0] === 'formulas_send' && x[1].tool_id === id);
  const lastTo = id => sent(id).pop()?.[1].sheet || '';
  const type = t => { q('#formulaSheet').value = t; q('#formulaSheet').dispatchEvent(new Event('input')); };
  prefs.lineMore = true;
  await wait(700);
  M.sheet = 'mine = 1\n';
  for (const t of M.tools)
    if (['blender', 'freecad'].includes(t.id))
      t.connected = t.live = true;
  await studio.refresh();
  studio.setPanelTab('connections');
  await wait(200);
  await line('Blender to FreeCAD');
  const own = 'Send the formulas made in Blender to FreeCAD';
  ok('there is an option', !!box(own) && !box(own).checked, D());
  box(own).click();
  await wait(300);
  ok(
    'waits for Start',
    /when the line is started/.test(D()) && !calls.some(c => c[0] === 'formulas_own'),
    D()
  );
  btn('Start').click();
  await wait(700);
  const base = Sh();
  ok('they are in the sheet, the user line stays', /width = 2\nhalf = width \/ 2\n$/.test(base), base);
  ok('and in FreeCAD', /width = 2/.test(lastTo('freecad')), lastTo('freecad'));
  ok('not sent back to Blender', !sent('blender').length);
  ok('says so', /2 lines sent to FreeCAD/.test(D()), D());
  M.own.blender[0] = 'width = 5';
  let t0 = performance.now();
  while (!/width = 5/.test(lastTo('freecad')) && performance.now() - t0 < 3000)
    await wait(10);
  ok('a change is there in under 300 ms', performance.now() - t0 < 300, performance.now() - t0);
  M.own.blender[1] = 'third = width / 3';
  await wait(400);
  ok('a renamed one replaces the old one', /third = width \/ 3/.test(Sh()) && !/half/.test(Sh()), Sh());
  type(Sh().replace('width = 5', 'width = 8'));
  await wait(800);
  ok(
    'one way: nothing goes back to Blender',
    M.own.blender[0] === 'width = 5' && /width = 8/.test(Sh()),
    Sh()
  );
  type('taken = 1\n' + Sh());
  await wait(300);
  M.own.blender.push('taken = 9');
  await wait(400);
  ok(
    'never over the user own line',
    /taken = 1/.test(Sh()) && !/taken = 9/.test(Sh()) && /Left out.*taken/.test(D()),
    D()
  );
  type(Sh() + 'broken\n');
  await wait(300);
  M.own.blender[0] = 'width = 6';
  await wait(400);
  ok('a mistake in the sheet is said', /Nothing is sent: line \d+/.test(D()), D());
  type(Sh().replace('broken\n', ''));
  await wait(400);
  ok('and then it goes on', /width = 6/.test(lastTo('freecad')), lastTo('freecad'));
  const too = 'Change them in FreeCAD too';
  ok('one way: FreeCAD may be let in', !!box(too) && !box(too).checked, D());
  box(too)?.click();
  await wait(400);
  type(Sh().replace('width = 6', 'width = 4'));
  await wait(900);
  ok('then a number goes back', M.own.blender[0] === 'width = 4', M.own.blender);
  ok('what is changed in FreeCAD is read', studio.formulas.both('freecad'));
  ok('and the line stays one way', !calls.some(c => c[0] === 'conn_save'), calls.filter(c => c[0] === 'conn_save'));
  const took = [];
  for (let n = 11; n < 19; n++) {
    await wait(300 + n * 13);
    t0 = performance.now();
    M.backFrom = { freecad: Sh().replace(/width = \d+/, `width = ${n}`) };
    while (M.own.blender[0] !== `width = ${n}` && performance.now() - t0 < 3000) await wait(5);
    M.backFrom = null;
    took.push(Math.round(performance.now() - t0));
  }
  ok('from FreeCAD into the sheet and on to Blender in under 300 ms', took.sort((a, b) => a - b)[4] < 300, took);
  btn('Choose formulas').click();
  await wait(200);
  const said = q('#formulaPane').textContent;
  ok('the Formulas tab says so too', /A number changed in (FreeCAD and Blender|Blender and FreeCAD) comes back/.test(said), said.slice(0, 300));
  studio.setPanelTab('connections');
  await line('Blender to FreeCAD');
  box(too)?.click();
  await wait(400);
  ok('off again: nothing comes back', !studio.formulas.both('freecad'));
  M.own.blender[0] = 'width = 6';
  await wait(400);
  box('Both ways')?.click() || qa('#connDetail input[type=radio]').find(r => r.value === 'both').click();
  await wait(400);
  ok('both ways: the option for one way is gone', !box(too), D());
  type(Sh().replace('width = 6', 'width = 7'));
  await wait(900);
  ok('both ways: a number goes back', M.own.blender[0] === 'width = 7', M.own.blender);
  M.deaf = true;
  type(Sh().replace('width = 7', 'width = 70'));
  await wait(1200);
  ok('Blender kept its own: the sheet follows', /width = 7\n/.test(Sh()), Sh());
  M.deaf = false;
  const g = calls.filter(c => c[0] === 'formulas_give').length;
  await wait(600);
  ok('and it is not asked over and over', calls.filter(c => c[0] === 'formulas_give').length === g);
  const s0 = sent('freecad').length;
  await wait(700);
  ok('quiet when nothing changes', sent('freecad').length === s0);
  btn('Stop').click();
  await wait(300);
  const r = calls.filter(c => c[0] === 'formulas_own').length;
  await wait(600);
  ok(
    'Stop ends it',
    calls.filter(c => c[0] === 'formulas_own').length === r && !studio.formulas.on('freecad')
  );
  ok('the lines stay in the sheet', /width = 7/.test(Sh()));
  await line('VS Code to Python');
  const py = qa('#connDetail label').find(l => /^Send the formulas from the file robot.py to Python/.test(l.textContent));
  ok('a script on the line', !!py, D());
  py.querySelector('input').click();
  await wait(100);
  btn('Start').click();
  await wait(700);
  ok(
    'an app without a link gets a file',
    M.wrote.length > 0 && /speed = 3/.test(M.wrote.at(-1)[1]) && /formulas-python.py for Python/.test(D()),
    D()
  );
  M.script = 'speed = 4\n';
  await wait(500);
  ok('again at each save', /speed = 4/.test(M.wrote.at(-1)[1]), M.wrote.length);
});
