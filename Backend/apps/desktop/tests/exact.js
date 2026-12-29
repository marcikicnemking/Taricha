// Exact shapes: a line from FreeCAD to SolidWorks, drawn in the picture and in the dialog.
test(async () => {
  const D = () => q('#connDetail').textContent;
  const app = id => qa('#connMap .map-app').find(n => n.dataset.app === id);
  M.links = [];
  for (const t of M.tools)
    if (['blender', 'freecad', 'solidworks'].includes(t.id))
      Object.assign(t, { connected: true, found: 'installed', live: t.id !== 'solidworks' });
  await studio.refresh();
  fire('connections-changed');
  studio.setPanelTab('connections');
  await wait(500);
  const connect = async (from, to) => {
    app(from).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 200, clientY: 200 }));
    await wait(80);
    qa('.task-menu [role=menuitem]').find(e => e.textContent.includes(`Connect to ${to}`)).click();
    await wait(500);
  };
  await connect('freecad', 'SolidWorks');
  ok('the line is there, without a file', M.links.length === 1 && M.links[0].to === 'solidworks' && M.links[0].file === '', JSON.stringify(M.links));
  ok('it follows all visible parts', M.links[0]?.all === true);
  const parts = () => qa('#connDetail label').find(l => l.offsetParent && l.textContent === 'Parts')?.querySelector('input');
  ok('its panel shows the parts', parts()?.checked === true, D());
  ok('and what happens', /exact shapes into a \.step file/.test(D()), D());
  qa('#connDetail button').find(b => b.offsetParent && b.textContent === 'Start').click();
  await wait(300);
  ok('Start starts it', M.links[0].state === 'live');
  // FreeCAD takes a while to load: a second Start meanwhile doesn't open it twice.
  Object.assign(M.tools.find(t => t.id === 'freecad'), { opens: true, live: false });
  H.open_tool = () => ({ help: 'Still loading' });
  await studio.refresh();
  const opened = () => calls.filter(c => c[0] === 'open_tool' && c[1].tool_id === 'freecad').length;
  const before = opened();
  for (const n of [1, 2]) {
    M.links[0].state = 'off';
    fire('connections-changed');
    await wait(300);
    qa('#connDetail button').find(b => b.offsetParent && b.textContent === 'Start').click();
    await wait(300);
    ok(`FreeCAD is opened once, after Start number ${n}`, opened() - before === 1, opened() - before);
  }
  // Blender has no exact shapes: nothing is made, and it says why.
  await connect('blender', 'SolidWorks');
  ok('not from Blender', M.links.length === 1, JSON.stringify(M.links));
  ok('the dialog says why', qa('.conn-row').some(r => r.offsetParent && /only from FreeCAD/.test(r.textContent)), qa('.conn-row').map(r => r.textContent));
});
