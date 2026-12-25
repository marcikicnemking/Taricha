// Apps shown inside: when their window comes in, leaves, is closed or can't be moved.
test(async () => {
  prefs.sizing = 'shared';
  const row = (t) => qa('#toolList button').find(b => b.getAttribute('aria-label') === t);
  const opens = () => calls.filter(c => c[0] === 'open_tool').length;
  await wait(900);
  Object.assign(M.tools[0], { connected: true, display_mode: 'inside' });
  M.win = 'ok';
  fire('tool-state-changed');
  await wait(900);
  ok('running app comes in', sheetsById.get('blender')?.seen === true);
  row('Open Blender').click();
  await wait(400);
  ok('Open on a running app starts nothing', opens() === 0, opens());
  M.win = 'closed';
  await wait(900);
  ok('closed app leaves', sheetsById.get('blender')?.closed === true);
  row('Open Blender').click();
  await wait(600);
  ok('Open after a close starts it again', opens() === 1, opens());
  M.win = 'busy';
  await wait(500);
  M.win = 'ok';
  await wait(500);
  ok('its window is taken', isOpen(sheetsById.get('blender')));
  M.win = 'closed';
  await wait(900);
  M.win = 'busy';
  row('Open Blender').click();
  await wait(600);
  ok('one that is still loading is not started twice', opens() === 1, opens());

  // No space before the app is there.
  const seen = id => {
    const n = sheetsById.get(id)?.node;
    return Boolean(n && !n.hidden && n.getClientRects().length);
  };
  const box = id => {
    const r = sheetsById.get(id).body.getBoundingClientRect();
    return [r.left, r.top, r.width, r.height].map(Math.round).join();
  };
  const stage = document.getElementById('stage');
  M.win = 'closed';
  await wait(1200);
  sheetsById.get('blender').opening = false;
  await wait(300);
  ok('closed: no space, the mark shows', !seen('blender') && !stage.classList.contains('has-sheets'));
  ok(
    'no button or text about opening it',
    !/isn't open|Open Blender|seconds/.test(stage.innerText),
    stage.innerText.trim().slice(0, 60)
  );
  row('Open Blender').click();
  await wait(500);
  ok('opening: still no space', !seen('blender') && !stage.classList.contains('has-sheets'));
  let p = M.placed.find(x => x.tool === 'blender');
  ok(
    'its spot is known already',
    p && !p.parked && p.w > 200 && p.h > 150,
    p && [p.x, p.y, p.w, p.h].map(Math.round).join()
  );
  const was = [p.x, p.y, p.w, p.h].map(Math.round).join();
  M.win = 'busy';
  await wait(400);
  ok('loading: still no space', !seen('blender'));
  M.win = 'ok';
  await wait(500);
  ok(
    'there: it has its space, right where it started',
    seen('blender') && box('blender') === was,
    box('blender')
  );

  // A second app beside it.
  Object.assign(M.tools[1], { connected: true, display_mode: 'inside' });
  M.wins = { blender: 'ok', freecad: 'closed' };
  fire('tool-state-changed');
  await wait(500);
  const alone = box('blender');
  ok('put Inside but not open: no space', !seen('freecad') && alone === was);
  row('Open FreeCAD').click();
  await wait(500);
  ok('while it opens the first keeps its size', !seen('freecad') && box('blender') === alone, box('blender'));
  p = M.placed.find(x => x.tool === 'freecad');
  ok(
    'it will be beside the first',
    p && !p.parked && p.w > 100 && p.w < p.h * 20 && [p.x, p.y, p.w, p.h].map(Math.round).join() !== alone
  );
  M.wins.freecad = 'ok';
  await wait(500);
  ok('then they share', seen('freecad') && seen('blender') && box('blender') !== alone);

  // One fills the workspace while the other opens.
  M.wins = { blender: 'ok+full', freecad: 'closed' };
  await wait(600);
  ok('maximized fills it', fullId === 'blender');
  row('Open FreeCAD').click();
  await wait(500);
  ok('it keeps filling it while the other opens', fullId === 'blender' && !seen('freecad'));
  M.wins = { blender: 'ok', freecad: 'ok' };
  await wait(600);
  ok('then both show', !fullId && seen('freecad') && seen('blender'));
  M.wins = { blender: 'closed', freecad: 'denied' };
  await wait(600);
  ok(
    'what the user must know still shows',
    seen('freecad') && /administrator/.test(sheetsById.get('freecad').body.innerText)
  );
});
