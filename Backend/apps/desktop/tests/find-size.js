// Find the size I changed: which number in FreeCAD gives the shape made in Blender. Nothing changes without a yes.
test(async () => {
  const D = () => q('#connDetail').textContent;
  const btns = t => qa('#connDetail button').filter(b => b.offsetParent && b.textContent === t);
  const click = async (t) => { btns(t)[0].click(); await wait(60); };
  const FIND = 'Find the size I changed';
  const sets = () => calls.filter(c => c[0] === 'conn_size_set').map(c => c[1]);
  const width = { name: 'plate_width', was: 60, value: 70, unit: 'mm' };
  await wait(700);
  for (const t of M.tools)
    if (['blender', 'freecad'].includes(t.id))
      t.connected = t.live = true;
  await studio.refresh();
  studio.setPanelTab('connections');
  await wait(200);
  const g = qa('#connMap .map-line')[0];
  g.focus();
  g.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  await wait(80);
  ok('not there while the line is off', !btns(FIND).length, D());
  M.links.forEach(l => { l.state = 'live'; });
  fire('connections-changed');
  await wait(200);
  ok('there for the parts from FreeCAD only', btns(FIND).length === 1, btns(FIND).length);
  ok('looks only after a click', !calls.some(c => c[0] === 'conn_size_find'));

  await click(FIND);
  ok('nothing fits', D().includes('No size in FreeCAD gives this shape of Plate.') && !btns('Yes').length, D());
  M.fits = 'No copy has another shape yet';
  await click(FIND);
  ok('says what is wrong', D().includes('No copy has another shape yet'), D());

  M.fits = [width];
  await click(FIND);
  ok('asks', D().includes('This looks like plate_width = 70 mm. Change it in FreeCAD?'), D());
  fire('connections-changed');
  await wait(200);
  ok('the question stays while the list is read again', btns('Yes').length === 1, D());
  await click('No');
  ok('no changes nothing', !sets().length && !btns('Yes').length && D().includes('Nothing changed in FreeCAD.'), D());
  await click(FIND);
  btns('Yes')[0].focus();
  const yes = btns('Yes')[0];
  yes.click();
  yes.click();
  await wait(60);
  const id = M.links[0].id;
  ok('yes changes it once', JSON.stringify(sets()) === JSON.stringify([{ id, part: 'Plate', size: width }]), sets());
  ok('and says so', D().includes('plate_width = 70 mm in FreeCAD now.') && !btns('Yes').length, D());
  ok('the keyboard keeps its place', document.activeElement === btns(FIND)[0], document.activeElement?.outerHTML);

  M.fits = [{ ...width, name: 'foot', value: 15 }, { ...width, name: '<b>rise</b>', value: 10.5, unit: '' }];
  await click(FIND);
  ok('two that fit: the user chooses', D().includes('2 sizes in FreeCAD give this shape') && btns('foot = 15 mm').length && btns('None').length && !btns('Yes').length, D());
  ok('a name is only text', !q('#connDetail b'));
  await click('foot = 15 mm');
  ok('sends the chosen one', sets()[1]?.size.name === 'foot', sets());
  M.no = 'foot was changed in FreeCAD meanwhile';
  await click(FIND);
  await click('foot = 15 mm');
  ok('a refusal is shown', D().includes(M.no), D());

  await click(FIND);
  const d = q('#connDetail');
  ok('fits at ' + innerWidth, d.scrollWidth <= d.clientWidth + 1, `${d.scrollWidth} ${d.clientWidth}`);
  M.links[0].state = 'off';
  fire('connections-changed');
  await wait(200);
  ok('gone when the line stops', !btns(FIND).length && !btns('foot = 15 mm').length, D());
});
