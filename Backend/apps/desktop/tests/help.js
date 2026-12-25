// The labels of open apps in the AI panel, and the guide in the Help menu.
test(async () => {
  const chips = () => qa('#contextChips .chip').map(x => x.dataset.key).join();
  H.place_tools = a => a.places.map(p => M.wins[p.tool] || 'closed');
  await wait(900);
  const [b, f, k] = M.tools;
  for (const t of [b, f])
    Object.assign(t, { connected: true, link: 'live', live: false, display_mode: 'outside' });
  Object.assign(k, { connected: true, link: 'files', live: false, display_mode: 'inside' });
  M.wins = {};
  fire('tool-state-changed');
  await wait(400);
  ok('connected but closed: no label', chips() === '', chips());
  b.live = f.live = true;
  fire('tool-state-changed');
  await wait(400);
  ok('open: labels', chips() === b.id + ',' + f.id, chips());
  q('#contextChips .chip').click();
  ok('x: gone, not sent', chips() === f.id && !contextTools().some(t => t.id === b.id), chips());
  fire('tool-state-changed');
  await wait(400);
  ok('stays gone', chips() === f.id);
  f.live = false;
  fire('tool-state-changed');
  await wait(400);
  ok('app closed: gone', chips() === '');
  f.live = true;
  fire('tool-state-changed');
  await wait(400);
  ok('open again: back', chips() === f.id);
  state.chips[k.id] = true;
  M.wins[k.id] = 'ok';
  await wait(700);
  ok('inside app without link', chips().includes(k.id), chips());
  M.wins[k.id] = 'closed';
  await wait(600);
  ok('its window closed: gone', !chips().includes(k.id), chips());
  q(`[data-key="${b.id} open"]`)?.click();
  await wait(200);
  ok('Open brings it back', chips().includes(b.id), chips());
  document.dispatchEvent(new KeyboardEvent('keydown', { key: 'F1', bubbles: true }));
  const d = $('helpDialog');
  ok('F1 opens the guide', d.open && !$('help-start').hidden);
  const nav = [...$('helpNav').children];
  let bad = [];
  for (const n of nav) {
    n.click();
    const v = qa('#helpText section:not([hidden])');
    if (v.length !== 1 ||
      v[0].id !== 'help-' + n.dataset.topic ||
      $('helpText').scrollWidth > $('helpText').clientWidth)
      bad.push(n.dataset.topic);
  }
  ok('all topics, one at a time, none too wide', nav.length === 11 && !bad.length, bad.join());
  d.close();
  qa('.menu-button').find(x => x.textContent === 'Help').click();
  const it = qa('.menu:not([hidden]) .menu-item');
  ok('in the menu', it.length === 14, it.map(x => x.textContent).join('|'));
  it[3].click();
  ok('opens at its topic', d.open && !$('help-connections').hidden);
});
