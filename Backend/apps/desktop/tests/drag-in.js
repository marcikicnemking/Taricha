// A window let go over the workspace, and the windows an app has on the desktop.
test(async () => {
  let desk = [], asked = [];
  H.outside_windows = a => { asked.push(a); return desk; };
  H.focus_tool = a => { M.focused = a; };
  H.place_tools = a => {
    M.placed = a.places;
    return a.places.map(p => M.wins[p.tool + (p.slot > 1 ? '#' + p.slot : '')] ||
      (p.window ? 'ok' : 'closed'));
  };
  const P = (id, s = 1) => M.placed.find(p => p.tool === id && p.slot === s);
  const D = () => q('dialog[open]');
  await wait(900);
  M.wins = {};
  Object.assign(M.tools[0], { connected: true, display_mode: 'outside' });
  const id = M.tools[0].id;
  fire('tool-state-changed');
  await wait(500);
  ok(
    'the core is told which apps to watch',
    asked.length > 0 && asked[0].page.room.length === 4,
    asked.length
  );
  fire('window-dropped', { tool: id, window: 11, title: 'one <b>.blend' });
  await wait(200);
  ok('a drop asks', D()?.textContent.includes('one <b>.blend'), D()?.textContent);
  {
    const d = D();
    d.querySelector('button:not([type=submit])').click();
    d.dispatchEvent(new Event('close'));
    await wait(200);
  }
  ;
  ok(
    'left on the desktop: back on top, not inside',
    M.focused?.window === 11 && !sheetsById.size && !D(),
    JSON.stringify([M.focused ?? null, sheetsById.size, !!D()])
  );
  fire('window-dropped', { tool: id, window: 11, title: 'one' });
  await wait(200);
  D().querySelector('[type=submit]').click();
  await wait(900);
  ok(
    'yes: this window goes inside',
    P(id)?.window === 11 && isOpen(sheetsById.get(id)) && !D(),
    JSON.stringify(M.placed)
  );
  fire('window-dropped', { tool: id, window: 22, title: 'two' });
  await wait(200);
  D().querySelector('[type=submit]').click();
  await wait(1200);
  ok(
    'a second one of the same app goes beside it',
    P(id, 2)?.window === 22 && P(id)?.window === 11 && sheetsOf(id).filter(isOpen).length === 2,
    JSON.stringify(M.placed)
  );
  fire('window-dropped', { tool: M.tools[1].id, window: 5, title: 'x' });
  await wait(200);
  ok('an app that is not connected asks nothing', !D());
  desk = [{ tool: id, window: 33, title: 'three' }, { tool: 'other', window: 4, title: 'no' }];
  savePrefs({ taskbar: true });
  renderTaskbar();
  await taskMenu(id);
  await wait(100);
  const items = qa('.task-menu .menu-item');
  ok(
    'the menu lists it',
    items.some(i => i.textContent.includes('Put inside: three')) &&
    !items.some(i => i.textContent.includes('Put inside: no')),
    items.map(i => i.textContent).join(' / ')
  );
  items.find(i => i.textContent.includes('three')).click();
  await wait(1200);
  ok('and puts it inside', P(id, 3)?.window === 33);
});
