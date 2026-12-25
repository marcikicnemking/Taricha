// The size of the apps in the workspace: pulling, dragging and arranging them, in both ways.
test(async () => {
  Element.prototype.setPointerCapture = () => { };
  const R = id => {
    const r = sheetsById.get(id).node.getBoundingClientRect();
    return { x: Math.round(r.left), y: Math.round(r.top), w: Math.round(r.width), h: Math.round(r.height) };
  };
  const J = o => JSON.stringify(o);
  const ev = (n, t, x, y) => n.dispatchEvent(new PointerEvent(t, {
    clientX: x,
    clientY: y,
    button: 0,
    pointerId: 1,
    bubbles: true,
    cancelable: true
  }));
  const drag = async (n, x, y, dx, dy) => {
    ev(n, 'pointermove', x, y);
    ev(n, 'pointerdown', x, y);
    ev(n, 'pointermove', x + dx / 2, y + dy / 2);
    ev(n, 'pointermove', x + dx, y + dy);
    await wait(150);
    const c = covered;
    ev(n, 'pointerup', x + dx, y + dy);
    await wait(300);
    return c;
  };
  const P = id => M.placed.find(p => p.tool === id);
  H.place_tools = a => {
    M.placed = a.places;
    return a.places.map(p => {
      const o = M.once;
      if (o && p.tool === 'freecad') {
        M.once = null;
        return o;
      }
      return M.wins[p.tool] || 'closed';
    });
  };
  await wait(900);
  for (const i of [0, 1, 2])
    Object.assign(M.tools[i], { connected: true });
  for (const i of [0, 1])
    M.tools[i].display_mode = 'inside';
  M.wins = { blender: 'ok', freecad: 'closed', kicad: 'ok' };
  fire('tool-state-changed');
  await wait(700);
  const room = els.sheets.getBoundingClientRect();
  ok(
    'free at first; one app fills it',
    isFree() && R('blender').w === Math.round(room.width),
    J(R('blender'))
  );
  M.wins.freecad = 'ok';
  await wait(500);
  {
    const b = R('blender'), f = R('freecad');
    ok(
      'a second one goes beside it, each its own size',
      b.x + b.w < f.x && Math.abs(b.w - f.w) < 3 && f.h === b.h && !P('blender').holes.length,
      J([b, f])
    );
    const F0 = sheetsById.get('freecad').frame, q = F0.getBoundingClientRect();
    await drag(F0, q.left + 2, q.top + 150, 80, 0);
    ok(
      'resized: the other stays, nothing shows behind',
      J(R('blender')) === J(b) && R('freecad').w === f.w - 80,
      J(R('blender'))
    );
    M.wins.freecad = 'minimized';
    await wait(300);
    ok('minimized: the other stays too', J(R('blender')) === J(b), J(R('blender')));
    bringBack(sheetsById.get('freecad'));
    M.wins.freecad = 'ok';
    await wait(400);
    M.wins.freecad = 'closed';
    await wait(400);
    ok('alone again: fills it', R('blender').w === Math.round(room.width), J(R('blender')));
    M.wins.freecad = 'ok';
    await wait(400);
    ok('and back', J(R('blender')) === J(b) && R('freecad').w === f.w - 80, J([R('blender'), R('freecad')]));
    freeBoxes().blender = { x: 0, y: 0, w: room.width, h: room.height };
    freeBoxes().freecad = { x: 40, y: 32, w: room.width * .62, h: room.height * .7 };
    {
      const a = freeBoxes(), k = a.freecad;
      delete a.freecad;
      a.freecad = k;
    }
    layOut();
    placeLoop();
    await wait(300);
  }
  const b0 = R('blender'), f0 = R('freecad');
  ok(
    'a second one lies on top, the first keeps its size',
    f0.w < b0.w &&
    b0.w === Math.round(room.width) &&
    sheetsById.get('freecad').level > sheetsById.get('blender').level,
    J(f0)
  );
  ok(
    'the lower window gets a hole for it',
    P('blender').holes.length === 1 && P('freecad').holes.length === 0,
    J(P('blender').holes)
  );
  const F = sheetsById.get('freecad').frame, fr = F.getBoundingClientRect();
  ev(F, 'pointermove', fr.right - 3, fr.top + 150);
  ok('edge says which way', F.dataset.side === 'r' && getComputedStyle(F).cursor === 'ew-resize');
  ev(F, 'pointermove', fr.right - 3, fr.bottom - 4);
  ok('corner too', F.dataset.side === 'br');
  const cov = await drag(F, fr.right - 3, fr.top + 150, -90, 0);
  const f1 = R('freecad');
  ok(
    'pulled: only that app changes',
    f1.w === f0.w - 90 && f1.h === f0.h && f1.x === f0.x && J(R('blender')) === J(b0),
    J(f1)
  );
  ok('windows let go while pulling, not after', cov && !covered && !studio.dragging);
  ok('kept', prefs.free.freecad.w === f1.w || Math.abs(prefs.free.freecad.w - f1.w) < 1);
  const f2r = F.getBoundingClientRect();
  await drag(F, f2r.left + 2, f2r.top + 2, 2000, 2000);
  const m = R('freecad');
  ok('never too small', m.w === 240 && m.h === 150, J(m));
  await drag(F, F.getBoundingClientRect().left + 2, F.getBoundingClientRect().top + 2, -100, -60);
  let a = R('freecad');
  M.wins.freecad = 'drag:500:300:30:-20';
  await wait(250);
  ok('no hole for the one being dragged', P('blender').holes.length === 0);
  M.wins.freecad = 'ok';
  M.once = 'drop:500:300:30:-20';
  await wait(300);
  let c = R('freecad');
  ok('dragged by its title bar', c.x > a.x && c.y < a.y && c.w === a.w, J([a, c]));
  M.wins.blender = 'live+used';
  await wait(300);
  ok(
    'used one comes on top',
    sheetsById.get('blender').level > sheetsById.get('freecad').level &&
    P('blender').holes.length === 0 &&
    P('freecad').holes.length === 1
  );
  ok('taskbar shows a covered app', onTop(sheetsById.get('blender')) && !onTop(sheetsById.get('freecad')));
  bringBack(sheetsById.get('freecad'));
  await wait(200);
  ok('and brings it up', onTop(sheetsById.get('freecad')));
  raise(sheetsById.get('blender'));
  await wait(100);
  ok(
    'on top for the page as well',
    +sheetsById.get('blender').node.style.zIndex > +sheetsById.get('freecad').node.style.zIndex
  );
  M.wins.blender = 'ok';
  await wait(200);
  M.wins.freecad = 'live+used';
  await wait(300);
  M.wins.freecad = 'ok';

  // The space changes
  const wB = R('freecad').w;
  prefs.free.blender = { x: 0, y: 0, w: 300, h: 200 };
  freeBoxes().blender = { x: 0, y: 0, w: 300, h: 200 };
  layOut();
  const s0 = J([R('blender').w, wB]);
  studio.setPanelSize('assistant', 500);
  await wait(300);
  ok('a smaller workspace leaves the apps', J([R('blender').w, R('freecad').w]) === s0, s0);
  studio.setPanelSize('assistant', 352);
  await wait(200);
  const sh = () => {
    const q = els.sheets.getBoundingClientRect();
    return ['blender', 'freecad'].every(k => {
      const r = R(k);
      return r.x >= q.left - 1 && r.x + r.w <= q.right + 1 && r.y + r.h <= q.bottom + 1;
    });
  };
  ok('all of it inside', sh());
  M.wins.blender = 'ok+full';
  await wait(300);
  ok(
    "maximized fills it",
    Math.abs(R("blender").w - q(".sheets-area").clientWidth) < 3 &&
    sheetsById.get('blender').frame.hidden,
    J(R('blender'))
  );
  M.wins.blender = 'ok';
  await wait(300);
  ok('and back', R('blender').w === 300, J(R('blender')));

  // Arrange with keys
  setArranging(true);
  await wait(100);
  const g = sheetsById.get('blender').node.querySelector('.sheet-grip');
  const k0 = R('blender');
  g.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
  g.dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowDown', shiftKey: true, bubbles: true }));
  await wait(100);
  const k1 = R('blender');
  ok('arrow keys move and resize', k1.x === k0.x + 16 && k1.h === k0.h + 16, J(k1));

  // Menu
  qa('.menu-button').find(x => x.textContent === 'Edit').click();
  await wait(100);
  const items = () => qa('.menu:not([hidden]) .menu-item').map(x => x.getAttribute('aria-checked') + x.textContent).filter(x => /other apps/.test(x));
  ok('choice in Edit', items().length === 2 && /^true.*keep/.test(items()[0]), items().join('; '));
  qa('.menu:not([hidden]) .menu-item').find(x => /grow or shrink/.test(x.textContent)).click();
  await wait(400);
  const b = R('blender'), f = R('freecad');
  ok(
    'shared: side by side, no frames',
    prefs.sizing === 'shared' &&
    Math.abs(b.w - f.w) < 3 &&
    !q('.sheet-frame') &&
    !P('blender').holes.length,
    J([b, f])
  );
  const seam = () => q('.seam'), sr = seam().getBoundingClientRect();
  ok(
    'handle in the gap',
    Math.abs(sr.left + sr.width / 2 - (b.x + b.w + 3)) < 3,
    J([sr.left, sr.width, b.x + b.w])
  );
  await drag(seam(), sr.left + 4, sr.top + 50, 120, 0);
  let b2 = R('blender'), f2 = R('freecad');
  ok(
    'one grows, the other shrinks',
    Math.abs(b2.w - b.w - 120) < 6 && Math.abs(b2.w + f2.w - b.w - f.w) < 3,
    J([b2, f2])
  );
  ok('kept', prefs.plan?.at?.length === 2);
  await drag(seam(), 0, 0, -3000, 0);
  ok('never too small', R('blender').w >= 230, J(R('blender')));
  seam().dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
  await wait(200);
  ok('double click: equal again', Math.abs(R('blender').w - R('freecad').w) < 3);
  const bk = R('blender').w;
  seam().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowRight', bubbles: true }));
  await wait(100);
  ok('arrow key', Math.abs(R('blender').w - bk - 16) < 2, R('blender').w - bk);

  // A third below one of them, sizes survive
  M.tools[2].display_mode = 'inside';
  fire('tool-state-changed');
  await wait(600);
  ok(
    'third joins',
    document.querySelectorAll('.seam').length === 2 &&
    ['blender', 'freecad', 'kicad'].every(k => !sheetsById.get(k).node.hidden),
    prefs.plan && J(plan)
  );
  const v = q('.resizer-h.seam');
  if (v) {
    const r = v.getBoundingClientRect(), l = R('kicad').h;
    await drag(v, r.left + 30, r.top + 4, 0, 50);
    ok('gap above and below', Math.abs(Math.abs(R('kicad').h - l) - 50) < 8, R('kicad').h - l);
  }
  else
    ok('gap above and below', false);
  ok('sizes read again', J(readPlan(JSON.parse(J(plan)))) === J(plan));
  ok(
    'bad sizes ignored',
    J(readPlan({ way: 'row', parts: ['a', 'b'], at: [1, -2] })) === J({ way: 'row', parts: ['a', 'b'] })
  );
  {
    const was = J(['blender', 'freecad', 'kicad'].map(R));
    setSizing('free');
    await wait(300);
    const now = J(['blender', 'freecad', 'kicad'].map(R));
    ok('switched: nothing jumps', was === now && !q('.seam'), was + now);
  }
  M.wins.freecad = 'closed';
  await wait(300);
  ok('closed one: frame goes', sheetsById.get('freecad').frame.hidden);
});
