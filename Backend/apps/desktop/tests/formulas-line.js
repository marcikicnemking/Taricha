// Choosing the formulas that go along one connection.
test(async () => {
  const n = (c, t) => calls.filter(x => x[0] === c && (!t || x[1].tool_id === t)).length;
  await wait(700);
  const F = studio.formulas,
    see = s => !!q(s).offsetParent,
    use = q('#formulaLineUse'),
    back = q('#formulaLineBack'),
    why = () => q('#formulaLineWhy').textContent,
    tab = () => studio.state.layout.panelTab;
  const type = t => { q('#formulaSheet').value = t; q('#formulaSheet').dispatchEvent(new Event('input')); };
  for (const id of ['blender', 'freecad']) {
    const t = M.tools.find(t => t.id === id);
    t.connected = t.live = true;
  }
  await studio.refresh();
  studio.setPanelTab('connections');
  let used = 0, stopped = 0;
  const L = (o = {}) => ({
    to: 'blender',
    apps: ['blender'],
    name: 'VS Code (simple_robot.py) – Blender',
    way: 'One way: Blender gets the numbers and sends nothing back.',
    used: false,
    use: async () => { used++; await F.send(['blender']); },
    stop: async () => { stopped++; F.stop(['blender']); },
    ...o
  });
  await F.open('freecad');
  ok('open: no bar', tab() === 'formulas' && !see('#formulaLine') && q('#formulaApp').value === 'freecad');
  ok('no toggle', !F.toggle);
  ok(
    'empty send is quiet',
    (await F.send(['blender'])).length === 0 && n('formulas_send') === 0 && !q('.formula-says.is-err')
  );
  await F.openFor(L());
  ok(
    'bar',
    see('#formulaLine') &&
    q('#formulaLine').textContent.includes('simple_robot.py') &&
    q('#formulaLine').textContent.includes('One way: Blender') &&
    q('#formulaApp').value === 'blender' &&
    document.activeElement.id === 'formulaSheet'
  );
  ok('empty: disabled, says why', use.disabled && /Write a formula/.test(why()), why());
  M.bad = true;
  type('x = 1 kg + 1 m\n');
  await wait(400);
  ok('mistake: disabled, says why', use.disabled && /line 2/.test(why()), why());
  ok('broken send is quiet', (await F.send(['blender'])).length === 0 && n('formulas_send') === 0);
  M.bad = false;
  type('a = 1 mm\n');
  await wait(400);
  ok('good: enabled', !use.disabled && why() === '');
  type('a = 2 mm\n');
  use.click();
  ok('busy', use.disabled);
  await wait(200);
  ok(
    'used with the newest text, then back',
    used === 1 &&
    tab() === 'connections' &&
    calls.filter(c => c[0] === 'formulas_send').pop()[1].sheet === 'a = 2 mm\n' &&
    F.on('blender') &&
    !see('#formulaLine'),
    used + tab()
  );
  await F.openFor(L());
  M.bad = true;
  type('bad\n');
  use.click();
  await wait(300);
  ok(
    'typed a mistake just before: stays',
    used === 1 && tab() === 'formulas' && use.disabled && /line 2/.test(why()),
    used + tab() + why()
  );
  M.bad = false;
  type('a = 2 mm\n');
  await wait(400);
  await F.openFor(L({ used: true }));
  ok('take off label', use.textContent === 'Take off this line' && !use.disabled);
  use.click();
  await wait(100);
  ok('taken off, back', stopped === 1 && !F.on('blender') && tab() === 'connections');
  await F.openFor(L());
  back.click();
  ok('back only returns', used === 1 && tab() === 'connections');
  await F.openFor(L());
  studio.setPanelTab('log');
  studio.setPanelTab('formulas');
  await wait(50);
  ok('another tab ends it', !see('#formulaLine') && q('#formulaSend').classList.contains('primary'));
  await F.openFor(L({ to: 'vscode', apps: [], way: '' }));
  ok(
    'file only',
    !see('#formulaLineUse') &&
    see('#formulaLineBack') &&
    /VS Code takes formulas as a file/.test(why()) &&
    see('#formulaFile') &&
    !see('#formulaSend'),
    why()
  );
  await F.openFor(L({ use: async () => { throw 'no luck'; } }));
  use.click();
  await wait(100);
  ok(
    'use fails: says it, stays',
    tab() === 'formulas' &&
    q('#formulaSays').textContent === 'no luck' &&
    !use.disabled &&
    see('#formulaLine')
  );
  await F.openFor(L({ used: true, stop: async () => { throw 'no stop'; } }));
  use.click();
  await wait(100);
  ok('stop fails: says it, stays', tab() === 'formulas' && q('#formulaSays').textContent === 'no stop');
  await F.openFor(L({ use: () => wait(300) }));
  use.click();
  await wait(50);
  studio.setPanelTab('log');
  await wait(400);
  ok('does not pull the user back', tab() === 'log');
  const was = __TAURI__.core.invoke;
  __TAURI__.core.invoke = async (c, a) => {
    if (c === 'formulas_send') {
      await wait(200);
      if (M.sendFail)
        throw 'asleep';
    }
    return was(c, a);
  };
  M.sendFail = true;
  await F.openFor(L());
  use.click();
  await wait(400);
  ok(
    'a refusal is still seen after going back',
    tab() === 'connections' &&
    !F.on('blender') &&
    qa('*').some(e => !e.children.length &&
      e.offsetParent &&
      e.textContent.includes('asleep'))
  );
  ok('send never rejects', (await F.send(['blender', 'freecad'])).length === 0);
  ok(
    'nor when two wait for one',
    (await Promise.all([F.send(['blender']), F.send(['blender'])])).flat().length === 0
  );
  M.sendFail = false;
  let s0 = n('formulas_send');
  const two = await Promise.all([F.send(['blender']), F.send(['blender', 'freecad'], ['freecad'])]);
  ok(
    'returns who follows, one send each',
    two[0].join() === 'blender' && two[1].join() === 'blender,freecad' && n('formulas_send') === s0 + 2,
    JSON.stringify(two)
  );
  await F.open('blender');
  const H = () => q('#formulaHint').textContent, sheet = () => q('#formulaSheet').value;
  ok(
    'hint for each',
    F.both('blender') &&
    !F.both('freecad') &&
    F.on('freecad') &&
    H() === 'Blender follows the sheet, and a number you change there comes back here. FreeCAD follows the sheet and sends nothing back.',
    H()
  );
  s0 = n('formulas_send');
  let r0 = n('formulas_read', 'freecad');
  const before = sheet();
  M.backFrom = { freecad: 'a = 9 mm\n' };
  await wait(2300);
  ok(
    'one way: read, nothing taken or sent on',
    sheet() === before && n('formulas_send') === s0 && n('formulas_read', 'freecad') >= r0 + 2,
    sheet()
  );
  M.backFrom = { freecad: 'arm_length = 900 mm\n' };
  M.tested = [{ name: 'arm_length', there: .9, same: true }, { name: 'reach', there: .25, same: true }];
  F.stop(['blender']);
  await F.open('freecad');
  await wait(1300);
  ok(
    'one way: its own number is shown as another one',
    !!q('#formulaRows .is-other') &&
    q('#formulaRows .is-other').textContent === '900 mm' &&
    document.querySelectorAll('#formulaRows .is-same').length === 1,
    q('#formulaRows').textContent
  );
  M.tested = null;
  M.backFrom = {};
  await F.send(['blender']);
  await wait(300);
  s0 = n('formulas_send');
  M.backFrom = { blender: 'a = 7 mm\n' };
  await wait(1500);
  M.backFrom = {};
  ok(
    'both ways: taken and sent on',
    sheet() === 'a = 7 mm\n' &&
    calls.filter(c => c[0] === 'formulas_send').pop()[1].tool_id === 'freecad' &&
    n('formulas_send') === s0 + 1,
    sheet()
  );
  await wait(300);
  s0 = n('formulas_send');
  await F.send(['freecad', 'blender'], ['blender']);
  ok('turned round, no new send', F.both('freecad') && !F.both('blender') && n('formulas_send') === s0);
  r0 = n('formulas_read', 'freecad');
  await wait(3050);
  ok('still one reader', n('formulas_read', 'freecad') - r0 <= 26, n('formulas_read', 'freecad') - r0);
  M.backFrom = { blender: 'a = 1 mm\n' };
  await wait(1300);
  ok('blender now one way', sheet() === 'a = 7 mm\n');
  M.backFrom = { freecad: 'a = 8 mm\n' };
  await wait(1300);
  M.backFrom = {};
  ok('freecad now both ways', sheet() === 'a = 8 mm\n');
  await wait(400);
  s0 = n('formulas_send');
  type('a = 3 mm\n');
  await wait(700);
  ok('the sheet reaches both', n('formulas_send') === s0 + 2);
  M.goneApp = 'blender';
  await wait(1300);
  M.goneApp = '';
  ok('one way: closed app is seen', !F.on('blender') && F.on('freecad'));
  F.stop(['blender', 'freecad']);
  const p = F.send(['blender']);
  await wait(50);
  F.stop(['blender']);
  ok('stopped on the way', (await p).length === 0 && !F.on('blender') && !F.both('blender'));
  await F.openFor(L({ name: 'VS Code (a_really_long_file_name_for_a_robot_arm_with_many_joints.py) – Blender, FreeCAD and QGIS' }));
  await wait(50);
  const d = q('#formulaPane');
  ok(
    'fits at ' + innerWidth,
    d.scrollWidth <= d.clientWidth && document.documentElement.scrollWidth <= innerWidth,
    d.scrollWidth + ' ' + d.clientWidth
  );
  await F.openFor(L());
  {
    const p = q('#formulaPane').getBoundingClientRect(), b = q('#formulaLine').getBoundingClientRect();
    ok(
      'bar in sight with the sheet focused',
      b.top >= p.top - 1 &&
      b.bottom <= p.bottom &&
      document.activeElement.id === 'formulaSheet' &&
      q('#formulaSheet').getBoundingClientRect().top >= b.bottom,
      b.top + ' ' + p.top
    );
  }
});
