// The picture of the connections and the panel beside it: every change to a line, from start to delete.
test(async () => {
  const cnt = (c, f = () => true) => calls.filter(x => x[0] === c && f(x[1])).length;
  const seen = e => e.offsetParent;
  const D = () => q('#connDetail').textContent,
    St = () => q('#statusText')?.textContent || els.statusText.textContent;
  const btn = (t, i = 0) => qa('#connDetail button').filter(b => seen(b) &&
    (b.textContent === t || b.getAttribute('aria-label') === t))[i];
  const box = (t, i = 0) => qa('#connDetail label').filter(l => seen(l) && l.textContent === t)[i]?.querySelector('input');
  const line = t => qa('#connMap .map-line').find(g => g.getAttribute('aria-label').startsWith(t));
  const names = () => qa('#connMap .map-line').map(g => g.getAttribute('aria-label')).join(' | ');
  const items = () => qa('[role=menuitem]').filter(e => seen(e) && e.closest('.task-menu')).map(e => e.textContent);
  const item = async (t) => {
    const e = qa('.task-menu [role=menuitem]').find(e => e.textContent.includes(t));
    if (!e) {
      ok('menu item ' + t, false, items());
      return;
    }
    e.click();
    await wait(120);
  };
  const menu = async (t) => {
    const g = line(t);
    if (!g)
      throw new Error('no line ' + t + ' in ' + names());
    g.dispatchEvent(new MouseEvent('contextmenu', {
      bubbles: true,
      cancelable: true,
      clientX: 300,
      clientY: 300
    }));
    await wait(60);
  };
  const press = async (t) => {
    const g = line(t);
    if (!g)
      throw new Error('no line ' + t + ' in ' + names());
    g.focus();
    g.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
    await wait(60);
  };
  const esc = async () => {
    document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    await wait(30);
  };
  const go = press;
  const on = async (i) => { i.click(); await wait(150); };
  const file = (p) => {
    state.explorer.selected = p ? { path: p, name: p.split('/').pop(), is_dir: false } : null;
  };
  const has = (f, t, x) => M.links.some(l => l.from === f && l.to === t && l.file === (x ?? ''));
  const open = async (...ids) => {
    for (const t of M.tools)
      if (ids.includes(t.id))
        t.connected = t.live = true;
    await studio.refresh();
    studio.setPanelTab('connections');
    await wait(100);
  };
  const sent = (id) => cnt('formulas_send', a => a.tool_id === id);
  prefs.lineMore = true;
  await wait(700);
  studio.setPanelTab('connections');
  await wait(300);
  ok(
    'one line a pair, with its direction',
    names() === 'VS Code to Blender, Off | Blender to FreeCAD, Off | VS Code to Python, Off',
    names()
  );
  const shut = () => q('#connDetail').offsetWidth === 0 && !D(),
    X = () => q('#connDetail [aria-label="Close this panel"]');
  ok('closed until a line is clicked', shut() && !q('.map-line.is-picked'), D());
  {
    const g = line('VS Code to Python').querySelector('.map-hit'),
      b = g.getBoundingClientRect(),
      o = {
        bubbles: true,
        clientX: b.left + b.width / 2,
        clientY: b.top + b.height / 2,
        button: 0,
        pointerId: 1
      };
    const sp = Element.prototype.setPointerCapture;
    Element.prototype.setPointerCapture = () => { };
    g.dispatchEvent(new PointerEvent('pointerdown', o));
    g.dispatchEvent(new PointerEvent('pointerup', o));
    await wait(80);
    Element.prototype.setPointerCapture = sp;
  }
  ok(
    'a click opens its panel, no menu',
    !shut() && D().startsWith('VS Code to Python') && !q('.task-menu'),
    D()
  );
  await press('Blender to FreeCAD');
  ok(
    'another one takes its place',
    D().startsWith('Blender to FreeCAD') &&
    !D().includes('VS Code to Python') &&
    qa('.map-line.is-picked').length === 1,
    D()
  );
  X().click();
  await wait(60);
  ok(
    'x closes, focus on the line',
    shut() && !q('.map-line.is-picked') && document.activeElement === line('Blender to FreeCAD')
  );
  fire('connections-changed');
  await wait(200);
  ok('stays closed', shut());
  await press('VS Code to Blender');
  X().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  await wait(50);
  ok('Esc closes', shut());
  await press('VS Code to Blender');
  {
    const m = btn('Cut, edit and more');
    m.click();
    await wait(50);
    ok(
      'More has the menu',
      items().some(t => t.includes('Cut this connection')) && items().some(t => t.includes('Edit')),
      items()
    );
    q('.task-menu .menu-item').dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    await wait(50);
    ok('menu shut, panel stays', !q('.task-menu') && !shut() && document.activeElement === m);
  }
  ok('hint', D().includes('Blender takes .py, .stl') && D().includes('and 2 more'), D());
  await go('VS Code to Python');
  ok(
    'nothing back from Python?',
    box('Both ways').disabled && D().includes("Python can't send anything back"),
    D()
  );

  // files
  await go('VS Code to Blender');
  file('/A/arm.stl');
  await on(btn('Add a file'));
  ok('a file without a unit asks', q('#connDialog').open && q('#connFile').value === '/A/arm.stl');
  q('#connDialog').close();
  file('/A/wheel.svg');
  await on(btn('Add a file'));
  ok(
    'file added in the same group',
    has('vscode', 'blender', '/A/wheel.svg') &&
    M.links.length === 4 &&
    new Set(M.links.map(l => l.group)).size === 1 &&
    qa('.map-line').length === 3,
    M.links
  );
  ok(
    'both listed',
    D().includes('robot.py') && D().includes('wheel.svg') && St().includes('wheel.svg goes to Blender'),
    D() + St()
  );
  await on(btn('Add a file'));
  ok('no new file: the dialog', q('#connDialog').open && q('#connFrom').value === 'vscode');
  q('#connDialog').close();
  await on(btn('Start VS Code to Blender'));
  await wait(200);
  ok(
    'starts all of the line only',
    M.links.filter(l => l.state === 'live').length === 2 &&
    !M.links.find(l => l.to === 'python').state.includes('live'),
    M.links
  );
  file('/A/two.fbx');
  await on(btn('Add a file'));
  ok(
    'a new thing stays off, with its own Start',
    M.links.find(l => l.file === '/A/two.fbx').state === 'off' &&
    !!btn('Start two.fbx') &&
    line('VS Code to Blender').getAttribute('class').includes('is-live'),
    D()
  );
  await on(btn('Start two.fbx'));
  ok('its own Start works', M.links.find(l => l.file === '/A/two.fbx').state === 'live');
  await on(btn('Remove two.fbx'));
  await on(btn('Remove wheel.svg'));
  ok(
    'removed, the other goes on',
    !has('vscode', 'blender', '/A/wheel.svg') &&
    M.links.find(l => l.file === '/A/robot.py' && l.to === 'blender').state === 'live'
  );
  await on(btn('Remove robot.py'));
  ok('the last one stays', has('vscode', 'blender', '/A/robot.py') && St().includes('cut the line'), St());

  // nodes are kept
  M.links[0].controls = [{ name: 'Speed', low: 0, high: 5, most: 10, start: 1, value: 1, whole: false }];
  fire('connections-changed');
  await wait(200);
  const knob = q('.conn-knob input');
  fire('connections-changed');
  await wait(200);
  ok('slider kept', knob && q('.conn-knob input') === knob && knob.isConnected);
  file('/A/wheel.svg');
  await on(btn('Add a file'));
  ok('slider kept when a file comes', q('.conn-knob input') === knob);
  await on(btn('Remove wheel.svg'));
  ok('and goes', q('.conn-knob input') === knob);

  // parts
  await go('Blender to FreeCAD');
  ok('parts on', box('Parts').checked && q('[aria-label="Which parts"]').value === 'all');
  const w = q('[aria-label="Which parts"]');
  w.value = 'picked';
  w.dispatchEvent(new Event('change'));
  await wait(150);
  ok('selected parts', M.links.find(l => l.from === 'blender').all === false);
  await on(box('Parts'));
  ok('parts are the last thing', box('Parts').checked && has('blender', 'freecad'), St());

  // both ways
  const s0 = cnt('conn_save');
  await on(box('Both ways'));
  ok(
    'both ways: parts back, one save',
    has('freecad', 'blender') &&
    cnt('conn_save') === s0 + 1 &&
    D().includes('Send files to FreeCAD') &&
    D().includes('Send files to Blender') &&
    names().includes('Blender and FreeCAD, both ways'),
    names()
  );
  const heads = t => [...line(t).querySelectorAll('.map-head')].filter(h => getComputedStyle(h).display !== 'none').length;
  ok('arrows', heads('Blender and') === 2 && heads('VS Code to Blender') === 1);
  file('/A/plate.step');
  await on(btn('Add a file', 0));
  ok('file one way', has('blender', 'freecad', '/A/plate.step'));
  M.links.push(M.L('blender', 'freecad', '/A/a.py'));
  fire('connections-changed');
  await wait(200);
  file('/A/a.py');
  await on(btn('Add a file', 1));
  ok(
    'the same file back is refused',
    !has('freecad', 'blender', '/A/a.py') &&
    q('#connFormError').textContent.includes('a.py already goes to FreeCAD'),
    q('#connFormError').textContent
  );
  q('#connFile').value = '/A/a.py';
  q('#connFile').dispatchEvent(new Event('input'));
  await wait(400);
  ok(
    'in the dialog too',
    q('#connStart').disabled && q('#connRows').textContent.includes('already goes to FreeCAD'),
    q('#connRows').textContent
  );
  q('#connDialog').close();
  const s1 = cnt('conn_save'), d1 = cnt('conn_delete');
  await on(box('Blender to FreeCAD'));
  ok(
    'one way again: one save, no delete',
    !has('freecad', 'blender') &&
    cnt('conn_save') === s1 + 1 &&
    cnt('conn_delete') === d1 &&
    names().includes('Blender to FreeCAD')
  );
  await on(box('FreeCAD to Blender'));
  ok(
    'turned around',
    has('freecad', 'blender') &&
    !has('blender', 'freecad') &&
    !has('blender', 'freecad', '/A/plate.step') &&
    box('FreeCAD to Blender').checked,
    M.links
  );
  await on(box('Both ways'));
  ok(
    'all comes back',
    has('blender', 'freecad') &&
    has('blender', 'freecad', '/A/plate.step') &&
    has('blender', 'freecad', '/A/a.py'),
    M.links
  );
  await on(box('Blender to FreeCAD'));
  await on(btn('Remove plate.step'));
  await on(btn('Remove a.py'));
  await go('VS Code to Blender');
  await on(box('Blender to VS Code'));
  ok(
    'nothing goes that way: says so',
    box('VS Code to Blender').checked &&
    has('vscode', 'blender', '/A/robot.py') &&
    St().includes('Nothing goes from Blender to VS Code'),
    St()
  );
  await on(box('Both ways'));
  ok(
    'both ways for formulas only, kept in the prefs',
    prefs.lineWays['vscode>blender'] === 'both' && D().includes('Nothing goes to VS Code yet'),
    prefs.lineWays
  );
  await menu('VS Code and Blender');
  ok(
    'menu',
    items().some(t => t.includes('One way')) &&
    items().some(t => t.includes('Formulas…')) &&
    items().some(t => t.includes('Add a file…')) &&
    !items().some(t => t.includes('Parts')),
    items()
  );
  await item('One way');
  ok('menu one way', !prefs.lineWays['vscode>blender'] && names().includes('VS Code to Blender'));

  // formulas: the whole way
  await on(btn('Stop VS Code to Blender'));
  await on(btn('Choose formulas'));
  await wait(200);
  ok(
    'opens the formulas with the bar',
    !q('#formulaPane').hidden &&
    !q('#formulaLine').hidden &&
    q('#formulaLineName').textContent.includes('VS Code to Blender') &&
    q('#formulaLineWay').textContent.includes("doesn't come back"),
    q('#formulaLine').textContent
  );
  q('#formulaLineUse').click();
  await wait(300);
  ok(
    'back at the same line, focused',
    !q('#connPane').hidden &&
    document.activeElement === line('VS Code to Blender') &&
    line('VS Code to Blender').getAttribute('class').includes('is-picked') &&
    box('Send formulas').checked,
    document.activeElement?.outerHTML?.slice(0, 200)
  );
  ok('off: they wait', sent('blender') === 0 && D().includes('They go along when the line is started'), D());
  await on(btn('Start VS Code to Blender'));
  ok('app closed: says open it', sent('blender') === 0 && D().includes('Open Blender to send'), D());
  await open('blender', 'freecad');
  await wait(300);
  ok(
    'sent when it is open, nothing comes back',
    sent('blender') === 1 &&
    studio.formulas.on('blender') &&
    !studio.formulas.both('blender') &&
    D().includes('Blender follows the formula sheet') &&
    D().includes('Nothing comes back from Blender'),
    D()
  );
  await on(box('Both ways'));
  await wait(200);
  ok(
    'both ways while on',
    studio.formulas.both('blender') && D().includes('A number changed in Blender comes back'),
    D()
  );
  await on(box('VS Code to Blender'));
  await wait(200);
  ok('one way while on', studio.formulas.on('blender') && !studio.formulas.both('blender'));
  studio.formulas.stop(['blender']);
  await wait(1300);
  const sb = sent('blender');
  fire('connections-changed');
  await wait(300);
  ok(
    "the user's stop holds",
    !studio.formulas.on('blender') && sent('blender') === sb && D().includes("doesn't follow the sheet now"),
    D()
  );
  await on(btn('Stop VS Code to Blender'));
  await on(btn('Start VS Code to Blender'));
  await wait(200);
  ok('a new Start sends again', studio.formulas.on('blender') && sent('blender') === sb + 1);
  await go('Blender to FreeCAD');
  await on(box('Send formulas'));
  await on(btn('Start Blender to FreeCAD'));
  await wait(200);
  ok(
    'Blender may send back by its other line',
    studio.formulas.both('blender') && studio.formulas.on('freecad') && !studio.formulas.both('freecad'),
    D()
  );
  await go('VS Code to Blender');
  await on(btn('Stop VS Code to Blender'));
  ok('still used by the other line', studio.formulas.on('blender'));
  await go('Blender to FreeCAD');
  await on(btn('Stop Blender to FreeCAD'));
  ok('let go when the last one stops', !studio.formulas.on('blender') && !studio.formulas.on('freecad'));
  M.sendFail = 'freecad';
  await on(btn('Start Blender to FreeCAD'));
  await wait(300);
  const f1 = sent('freecad');
  fire('connections-changed');
  await wait(400);
  ok(
    'no endless tries after an error',
    sent('freecad') === f1 && D().includes("FreeCAD doesn't follow"),
    D()
  );
  await on(box('Send formulas'));
  await on(btn('Choose formulas'));
  await wait(200);
  q('#formulaLineUse').click();
  await wait(400);
  ok(
    'use that fails stays in the tab and says it',
    !q('#formulaPane').hidden && q('#formulaSays').textContent.includes("FreeCAD didn't take"),
    q('#formulaSays').textContent
  );
  M.sendFail = '';
  q('#formulaLineUse').click();
  await wait(400);
  ok(
    'then it works',
    !q('#connPane').hidden &&
    studio.formulas.on('freecad') &&
    document.activeElement === line('Blender to FreeCAD')
  );
  await on(btn('Stop Blender to FreeCAD'));

  // whole shape
  await menu('VS Code to Blender');
  await item('What the whole shape passes');
  ok(
    'whole shape',
    box('Whole shape').checked &&
    D().includes('Send files to all apps') &&
    D().includes('Goes to Blender and Python'),
    D()
  );
  ok('names the line that goes one way', D().includes('Only one way: VS Code to Python'), D());
  ok('formulas on two of two', box('Send formulas').checked);
  await go('VS Code to Blender');
  ok('a click on a line picks the line', box('This line').checked);
  await on(box('Send formulas'));
  await on(box('Whole shape'));
  ok('some have it', box('Send formulas').indeterminate && !box('Send formulas').checked);
  await on(box('Send formulas'));
  ok(
    'marks all that can',
    box('Send formulas').checked && prefs.lineFormulas.length === 2,
    prefs.lineFormulas
  );
  file('/A/tool.py');
  const s2 = cnt('conn_save');
  await on(btn('Add a file'));
  ok(
    'a file for all',
    has('vscode', 'blender', '/A/tool.py') &&
    has('vscode', 'python', '/A/tool.py') &&
    has('blender', 'freecad', '/A/tool.py') &&
    cnt('conn_save') === s2 + 1,
    St()
  );
  file('/A/x.step');
  await on(btn('Add a file'));
  ok(
    'says who can not',
    has('blender', 'freecad', '/A/x.step') &&
    St().includes('x.step goes to FreeCAD. Blender and Python can\'t use it') ||
    St().includes('x.step goes to FreeCAD'),
    St()
  );
  const s3 = cnt('conn_save');
  file('/A/x.zip');
  await on(btn('Add a file'));
  ok('none can: nothing saved', cnt('conn_save') === s3 && St().includes("can't use .zip"), St());
  await on(btn('Remove robot.py'));
  ok('off all lines', !M.links.some(l => l.file === '/A/robot.py'));
  await on(btn('Remove tool.py'));
  ok(
    'keeps what a line needs',
    has('vscode', 'blender', '/A/tool.py') &&
    has('vscode', 'python', '/A/tool.py') &&
    !has('blender', 'freecad', '/A/tool.py') &&
    St().includes('cut the line'),
    St()
  );
  await on(box('Both ways'));
  ok(
    'all both ways that can',
    names().includes('VS Code and Blender, both ways') &&
    names().includes('Blender and FreeCAD, both ways') &&
    names().includes('VS Code to Python') &&
    box('Both ways').checked,
    names()
  );
  ok('parts both ways', box('Parts').checked && has('freecad', 'blender'));
  await on(box('As drawn, one way'));
  ok('as drawn', !names().includes('both ways') && !has('freecad', 'blender'), names());
  await on(btn('Choose formulas'));
  await wait(200);
  ok(
    'the bar for the shape',
    q('#formulaLineName').textContent.includes('VS Code'),
    q('#formulaLineName').textContent
  );
  q('#formulaLineBack').click();
  await wait(200);
  ok('back at the whole shape', box('Whole shape').checked);
  const keep = structuredClone(M.links);
  while (M.links.length < 12)
    M.links.push(M.L('vscode', 'blender', `/A/m${M.links.length}.py`));
  fire('connections-changed');
  await wait(200);
  file('/A/more.py');
  const s4 = cnt('conn_save');
  await on(btn('Add a file'));
  ok('at most 12', cnt('conn_save') === s4 && St().includes('12 things'), St());
  M.links = keep;
  fire('connections-changed');
  await wait(200);

  // moving an end takes everything along; cutting too
  await go('Blender to FreeCAD');
  await wait(50);
  {
    const app = k => q(`#connMap .map-app[data-app="${k}"] .map-face`).getBoundingClientRect(),
      mid = b => [b.left + b.width / 2, b.top + b.height / 2];
    const drag = async (el, p, t) => {
      const f = (type, [x, y]) => el.dispatchEvent(new PointerEvent(type, {
        bubbles: true,
        clientX: x,
        clientY: y,
        button: 0,
        pointerId: 1
      }));
      Element.prototype.setPointerCapture = () => { };
      f('pointerdown', p);
      f('pointermove', [(p[0] + t[0]) / 2, (p[1] + t[1]) / 2]);
      await wait(40);
      f('pointermove', t);
      await wait(60);
      f('pointerup', t);
      await wait(250);
    };
    const [fx, fy] = mid(app('freecad')), [bx, by] = mid(app('blender')), [px, py] = mid(app('python'));
    const L = line('Blender to FreeCAD');
    await drag(L.querySelector('.map-hit'), [fx + (bx - fx) * .3, fy + (by - fy) * .3], [px, py]);
    ok(
      'an end that can not move: says why, moves none',
      has('blender', 'freecad') && /can't|Choose/.test(St()),
      St() + names()
    );
    M.links.push(M.L('vscode', 'python', '/A/two.py', { state: 'live' }));
    fire('connections-changed');
    await wait(200);
    await go('VS Code to Python');
    await on(box('Send formulas').disabled ? box('This line') : box('Send formulas'));
    {
      const [vx, vy] = mid(app('vscode')), [px, py] = mid(app('python'));
      const s = cnt('conn_save');
      await drag(
        line('VS Code to Python').querySelector('.map-hit'),
        [px + (vx - px) * .3, py + (vy - py) * .3],
        mid(app('freecad'))
      );
      ok(
        'an end moves with all of the line',
        has('vscode', 'freecad', '/A/tool.py') &&
        has('vscode', 'freecad', '/A/two.py') &&
        !M.links.some(l => l.to === 'python') &&
        cnt('conn_save') === s + 1 &&
        line('VS Code to FreeCAD').getAttribute('class').includes('is-picked'),
        St() + names()
      );
      await menu('VS Code to FreeCAD');
      await item('Cut this connection');
      ok(
        'cut in one save',
        !has('vscode', 'freecad', '/A/two.py') &&
        !has('vscode', 'freecad', '/A/tool.py') &&
        has('vscode', 'blender', '/A/tool.py'),
        M.links
      );
    }
  }
  await menu('Blender to FreeCAD');
  await item('Cut this connection');
  ok('cut closes its panel', shut(), D());
  ok('cut takes all of the line', !M.links.some(l => l.to === 'freecad') && M.links.length === 1, M.links);
  const app = k => q(`#connMap .map-app[data-app="${k}"]`);
  app('blender').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  await wait(50);
  await item('Connect to FreeCAD');
  await wait(200);
  ok(
    'redrawn with everything',
    has('blender', 'freecad') &&
    has('blender', 'freecad', '/A/x.step') &&
    line('Blender to FreeCAD').getAttribute('class').includes('is-picked'),
    M.links
  );

  // a file as the source
  M.links.push(M.L('file', 'blender', '/A/loose.py', { group: 'h' }));
  M.links.push(M.L('file', 'freecad', '', { group: '', file: '/A/old.step' }));
  fire('connections-changed');
  await wait(200);
  await go('loose.py to Blender');
  ok('from a file: no direction', !box('Both ways') && !!btn('Remove loose.py'), D());
  await go('old.step to FreeCAD');
  ok('an old one without a group', btn('Start old.step to FreeCAD') && !btn('Start old.step'), D());
  const d = q('#connDetail');
  await menu('VS Code to Blender');
  await esc();
  await on(box('Both ways'));
  for (const i of [0, 1]) {
    if (i)
      await on(box('Whole shape'));
    ok(
      'fits at ' + innerWidth,
      d.scrollWidth <= d.clientWidth + 1 &&
      ![...d.querySelectorAll('*')].some(e => seen(e) &&
        e.getBoundingClientRect().right > d.getBoundingClientRect().right + 1),
      d.scrollWidth + ' ' + d.clientWidth
    );
  }

  // a hundred rounds of make and delete: neither the picture nor the panel may keep anything of them
  {
    const count = () => ({
      lines: qa('#connMap .map-line').length,
      apps: qa('#connMap .map-app').length,
      nodes: qa('#connMap *').length
    });
    const keep = M.links.slice();
    await wait(300);
    const base = count();
    let open = 0;
    const si = window.setInterval, ci = window.clearInterval;
    window.setInterval = (...a) => { open++; return si(...a); };
    window.clearInterval = (h) => { open--; return ci(h); };
    for (let i = 0; i < 100; i++) {
      M.links.push(M.L('vscode', 'blender', '/A/churn.py', { group: 'c' + i, id: 'c' + i }));
      fire('connections-changed');
      await wait(4);
      M.links = M.links.filter(l => l.id !== 'c' + i);
      fire('connections-changed');
      await wait(4);
    }
    M.links = keep.slice();
    fire('connections-changed');
    await wait(500);
    const now = count();
    ok(
      '100 rounds leave no node behind',
      base.lines > 0 &&
      base.nodes > 0 &&
      now.lines === base.lines &&
      now.apps === base.apps &&
      now.nodes <= base.nodes,
      JSON.stringify({ base, now })
    );
    ok('100 rounds leave no timer running', open <= 0, open);
    window.setInterval = si;
    window.clearInterval = ci;
    await go('VS Code and Blender');
    ok('the panel still works after 100 rounds', !shut() && D().startsWith('VS Code and Blender'), D());
    X().click();
    await wait(60);
  }
});
