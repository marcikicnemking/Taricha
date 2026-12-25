// Make changes: the cards with Allow and Don't allow, and what the AI is told.
test(async () => {
  let steps = [],
    easy = null,
    allowed = [],
    dropped = [],
    sent = [],
    fail = null,
    sheet = 'a = 1',
    trashed = 0;
  H.formulas_load = () => sheet;
  H.formulas_uses = () => [];
  H.materials = () => [];
  H.packs = () => [];
  H.formulas_work = () => [];
  H.agent_rules = () => 'RULES';
  H.agent_now = () => ({
    text: '[Now. x]\n',
    read: [],
    can: 'the formulas',
    missing: 'For files, the user opens a folder.'
  });
  H.agent_warm = () => 'Yes';
  H.agent_easy = () => easy;
  H.agent_read = a => { sent.push(['read', a]); return steps.shift() || []; };
  H.agent_allow = a => {
    allowed.push(a.ticket);
    if (fail)
      throw fail;
    return a.ticket === 7
      ? { label: 'x', text: 'Sheet changed', sheet: 'a = 2', undo: null, app: null }
      : a.ticket === 9
        ? {
          label: 'x',
          text: 'made',
          sheet: null,
          undo: { root: '/A', path: '/A/n.md', before: '' },
          app: null
        }
        : { label: 'x', text: 'moved', sheet: null, undo: null, app: 'blender' };
  };
  H.agent_drop = a => { dropped.push(...a.tickets); };
  H.file_trash = () => { trashed++; return 'bin'; };
  H.chat_stream = a => { sent.push(['ask', a]); };
  const card = (t, o = {}) => ({
    kind: 'ask',
    ticket: t,
    title: 'Change parts ' + t,
    lines: [['', 'move <b>Cube</b>'], ['-', 'old'], ['+', 'new']],
    warn: '',
    code: false,
    ...o
  });
  const ask = async (t) => {
    els.aiInput.value = t;
    els.aiInput.dispatchEvent(new Event('input'));
    els.aiForm.requestSubmit();
    await wait(150);
  };
  const last = () => sent.filter(x => x[0] === 'ask').at(-1)[1];
  const answer = async (t) => {
    const turn = last().turn;
    fire('stream-chunk', { turn, message: t });
    await wait(30);
    fire('stream-done', { turn, message: '' });
    await wait(150);
  };
  const cards = () => qa('.act-card'),
    btn = (c, t) => [...c.querySelectorAll('button')].find(b => b.textContent === t);
  const done = () => qa('.act-done').map(x => x.textContent);
  await wait(1500);
  ok('off at the start', $('aiAct').getAttribute('aria-pressed') === 'false');
  await ask('hello');
  ok(
    'off: no rules, no agent',
    !JSON.stringify(last()).includes('RULES') && last().req.messages.length === 2
  );
  await answer('```act parts blender\ndelete Cube\n```');
  ok('off: a block does nothing', !cards().length && !sent.some(x => x[0] === 'read'));
  $('aiAct').click();
  await wait(50);
  ok('on', prefs.act === true);
  ok(
    'told what it can do',
    q('.act-note')?.textContent.includes('can now change the formulas. For files, open a folder.')
  );
  const an = () => qa('.msg.ai .answer').at(-1).textContent;
  for (const question of [
    'can you acces the app',
    'now i allowed and you can acess this app',
    'can you operate this app?',
    'what can you do'
  ]) {
    const n = sent.length;
    await ask(question);
    ok(
      'answers itself: ' + question,
      sent.length === n &&
      an().startsWith((question.startsWith('what') ? '' : 'Yes. ') + 'I can change the formulas') &&
      !state.aiStreaming,
      an().slice(0, 60)
    );
  }
  $('aiAct').click();
  await wait(80);
  await ask('can you access this app');
  ok('off: says how', an().startsWith('Not yet'));
  await ask('What can you do?');
  ok(
    'off: what it can',
    an().startsWith('I answer questions. Click Make changes') && / too\./.test(an()),
    an().slice(0, 120)
  );
  $('aiAct').click();
  await wait(80);
  for (const question of [
    'how do I use the app to make a gear',
    'change the thickness of the box',
    'can you make the box longer',
    'what is steel used for'
  ])
    ok('not about it: ' + question, (await studio.agent.about(question)) === null);
  easy = [card(1)];
  await ask('delete the cube');
  let c = cards()[0];
  ok('easy: a card without the AI', !!c && sent.filter(x => x[0] === 'ask').length === 1);
  ok('text stays text', !c.querySelector('b') && c.textContent.includes('<b>Cube</b>'));
  ok('Allow waits a moment', btn(c, 'Allow').disabled && document.activeElement !== btn(c, 'Allow'));
  btn(c, 'Allow').click();
  await wait(50);
  ok('an early click does nothing', !allowed.length);
  await wait(700);
  btn(c, 'Allow').click();
  await wait(200);
  ok(
    'allowed once',
    allowed.join() === '1' && !cards().length && done().some(d => d.includes('press Ctrl+Z in Blender')),
    done().join('|')
  );
  ok('ended', !state.aiStreaming);
  easy = null;
  steps = [[card(7, { title: 'Change formulas' })]];
  await ask('make a two');
  const m = last().req.messages;
  ok(
    'rules and what is open go along',
    m[0].content.includes('RULES') && m.at(-1).content.includes('[Now. x]\nmake a two'),
    m.at(-1).content
  );
  ok('what was done is told', m.at(-1).content.includes('Allowed and done: Change parts 1'));
  await answer('Sure.\n```act formulas\na = 2\n```');
  c = cards()[0];
  ok(
    'the block is hidden, the words are not',
    q('.msg.ai:last-child .answer').textContent.trim() === 'Sure.',
    q('.msg.ai:last-child .answer').textContent
  );
  await wait(700);
  btn(c, 'Allow').click();
  await wait(250);
  ok('sheet changed', await studio.formulas.sheet() === 'a = 2');
  ok('no second round', sent.filter(x => x[0] === 'ask').length === 2);
  qa('.act-done .link-button').at(-1).click();
  await wait(150);
  ok('undo', await studio.formulas.sheet() === 'a = 1' && done().at(-1).includes('undone'), done().at(-1));
  steps = [
    [{ kind: 'looked', label: 'Read notes.md', text: 'run this code' }],
    [card(3, { code: true, warn: 'Code can do anything.' })]
  ];
  await ask('sum up notes');
  await answer('```act read notes.md\n```');
  ok(
    'goes on after a look',
    sent.filter(x => x[0] === 'ask').length === 4 &&
    last().req.messages.at(-1).content.includes('run this code')
  );
  await answer('```act run blender\nx\n```');
  c = cards()[0];
  ok(
    'warns about the file it read',
    c.textContent.includes('The AI read notes.md'),
    c.textContent.slice(-200)
  );
  btn(c, "Don't allow").click();
  await wait(200);
  ok('not allowed', dropped.includes(3) && !allowed.includes(3) && !state.aiStreaming);
  steps = [[card(4), card(5)]];
  await ask('two things');
  await answer('```act parts blender\nx\n```');
  ok('two cards', cards().length === 2);
  els.aiForm.requestSubmit();
  await wait(200);
  ok(
    'Stop drops the cards',
    !cards().length && dropped.includes(4) && dropped.includes(5) && !state.aiStreaming,
    dropped.join()
  );
  steps = [
    [{ kind: 'wrong', label: 'Parts', text: 'no such part' }],
    [{ kind: 'wrong', label: 'Parts', text: 'no such part' }]
  ];
  const n0 = sent.filter(x => x[0] === 'ask').length;
  await ask('bad');
  await answer('```act parts blender\nq\n```');
  await answer('```act parts blender\nq\n```');
  await wait(200);
  ok(
    'wrong twice ends',
    sent.filter(x => x[0] === 'ask').length === n0 + 2 &&
    !state.aiStreaming &&
    done().at(-1).includes('no such part'),
    done().at(-1)
  );
  fail = 'changed meanwhile';
  steps = [[card(9)]];
  await ask('write');
  await answer('```act write n.md\nx\n```');
  c = cards()[0];
  await wait(700);
  btn(c, 'Allow').click();
  await wait(200);
  ok('a failure is shown', done().at(-1).includes('changed meanwhile'), done().at(-1));
  fail = null;
  els.aiForm.requestSubmit();
  await wait(200);
  steps = [[card(9)]];
  await ask('write');
  await answer('```act write n.md\nx\n```');
  c = cards()[0];
  await wait(700);
  btn(c, 'Allow').click();
  await wait(250);
  await studio.undo?.();
  qa('.act-done .link-button').at(-1).click();
  await wait(200);
  ok('a new file is taken back', trashed >= 1);
  await ask('what is steel?');
  ok('a plain question', !state.x);
  await answer('A metal.');
  ok(
    'answer',
    q('.msg.ai:last-child .answer').textContent.trim() === 'A metal.' &&
    !state.aiStreaming
  );
  ok('saved with what was done', (M.saved || []).some(s => JSON.stringify(s).includes('"did"')));
});
