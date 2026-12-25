// When Taricha starts: the apps from last time come back, or the workspace stays empty.
test(async () => {
  const opened = () => calls.filter(c => c[0] === 'open_tool').map(c => c[1].tool_id).join();
  const inn = () => ['blender', 'freecad', 'kicad'].filter(i => isOpen(sheetsById.get(i))).join();
  const saved = () => (JSON.parse(localStorage.getItem('studio.prefs')).open || ['none']).join();
  const row = (t) => qa('#toolList button').find(b => b.getAttribute('aria-label') === t);
  await wait(2500);
  if (CASE === 'on') {
    ok('only the closed one is started', opened() === 'freecad', opened());
    ok('the running one is in, a third one stays out', inn() === 'blender', inn());
    ok('list kept while one loads', saved() === 'blender,freecad', saved());
    M.wins.freecad = 'ok';
    await wait(600);
    ok('both in', inn() === 'blender,freecad', inn());
    M.wins.blender = 'closed';
    await wait(900);
    ok('closed: still in the list for a moment', saved() === 'blender,freecad', saved());
    await wait(3500);
    ok('then not', saved() === 'freecad', saved());
    row('Open KiCad').click();
    await wait(900);
    ok(
      'Open brings the third in, without starting it',
      inn() === 'freecad,kicad' && opened() === 'freecad',
      inn() + ' / ' + opened()
    );
    ok('and it is remembered', saved() === 'freecad,kicad', saved());
  }
  if (CASE === 'off') {
    ok('nothing started', opened() === '', opened());
    ok('nothing comes in', inn() === '', inn());
    await studio.setToolMode('kicad', 'inside');
    await wait(900);
    ok('Inside brings it in', inn() === 'kicad', inn());
    row('Open Blender').click();
    await wait(900);
    ok('Open brings it in', inn() === 'blender,kicad' && opened() === '', inn() + ' / ' + opened());
    await wait(3300);
    ok('remembered, for when it is on again', saved() === 'blender,kicad', saved());
  }
  if (CASE === 'old') {
    ok('no list yet: as before', inn() === 'blender,kicad' && opened() === '', inn() + ' / ' + opened());
    ok('the list starts', saved() === 'blender,kicad', saved());
  }
  qa('.menu-button').find(b => /Edit/.test(b.textContent)).click();
  await wait(200);
  const it = qa('.menu [role^=menuitem]').filter(b => /last time|empty workspace/.test(b.textContent));
  ok(
    'in the Edit menu',
    it.length === 2 && it[CASE === 'off' ? 1 : 0].getAttribute('aria-checked') === 'true',
    it.map(b => b.textContent + b.getAttribute('aria-checked')).join('|')
  );
  it[CASE === 'off' ? 0 : 1].click();
  await wait(200);
  ok('the choice is kept', JSON.parse(localStorage.getItem('studio.prefs')).sameApps === (CASE === 'off'));
});
