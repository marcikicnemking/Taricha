// The parts every day needs: connecting an app, the Explorer, the terminal, the AI panel and its sessions.
test(async () => {
  const toggle_rule = () => {
    const r = qa("#customList .custom-item").find(x => x.textContent.includes("Rule"));
    r.querySelector("input").click();
  };
  const btn = (t) => qa('#toolList button').find(b => b.getAttribute('aria-label') === t);
  M.customDelay = 400;
  M.scanDelay = 300;
  await wait(150);

  // local scan while app scan runs
  q('#providerCard').open = true;
  await wait(60);
  ok('local models scanned during app scan', calls.some(c => c[0] === 'scan_local_models'));
  q('#providerCard').open = false;
  await wait(500);

  // focus after connect
  btn('Connect Blender').focus();
  btn('Connect Blender').click();
  await wait(80);
  ok(
    'focus kept after Connect',
    document.activeElement.closest('.tool')?.textContent.includes('Blender'),
    document.activeElement.textContent.slice(0, 20)
  );
  let n = 0;
  const mo = new MutationObserver(() => n++);
  mo.observe(q('#toolList'), { childList: true });
  fire('activity-logged');
  fire('tool-state-changed');
  fire('activity-logged');
  await wait(60);
  ok('tool list not redrawn for a log line', n === 0, n);

  // stale refresh
  // customize wait: message sent while scan running
  await wait(900); // initial 1500 timer: now in flight
  q('#aiInput').value = '/fix-it now';
  q('#aiInput').dispatchEvent(new Event('input'));
  sendAIMessage();
  await wait(1200);
  let cs = calls.filter(c => c[0] === 'chat_stream').pop();
  ok('customizations used during a scan', cs && cs[1].req.messages[0].content.includes('BODY s1'));
  ok(
    'prompt expanded',
    cs && JSON.stringify(cs[1].req.messages).includes('BODY p1'),
    cs && JSON.stringify(cs[1].req.messages.at(-1))
  );
  ok(
    'provider named in step',
    qa('.step-detail').some(x => x.textContent === 'OpenAI')
  );
  const turn = cs[1].turn;

  // streaming equality
  const pieces = [
    '# Title\n\nHello **bold** and `code`\nmore\n\n- a\n- b\n\n- c\n  cont\n\n',
    '```js\nlet a = 1;\n\nlet b;\n```\n',
    '| a | b |\n|---|---|\n| 1 | 2 |\n\n',
    '1. x\n2. y\n\n> q\n\n---\n\n',
    'text *em* [l](u) end\n',
    '   \n',
    '```\nopen\n\nblock'
  ];
  let full = '';
  const doc = (pieces.join('')).repeat(1);
  let bad = 0;
  for (let i = 0; i < doc.length; i += 3) {
    const c = doc.slice(i, i + 3);
    full += c;
    fire('stream-chunk', { turn, message: c });
    flushAnswer(active.current);
    const d = el('div', {}, renderMarkdown(full));
    if (d.innerHTML !== active.current.answer.innerHTML)
      bad++;
  }
  ok('streamed answer = full render at every step', bad === 0, bad);
  let diff = 0;
  const bits = [
    '\n',
    '\n\n',
    '```',
    '```js\n',
    ' ',
    '- x',
    '| a |',
    '\r\n',
    'text',
    '**b**',
    '1. ',
    '> q',
    '# h',
    '  y',
    '\n```\n'
  ];
  for (let k = 0; k < 400; k++) {
    const cur = { text: '', settled: 0, tail: [], answer: el('div'), session: {}, reasoning: '' };
    for (let j = 0; j < 40; j++) {
      cur.text += bits[Math.floor(Math.random() * bits.length)];
      flushAnswer(cur);
    }
    const d = el('div', {}, renderMarkdown(cur.text));
    if (d.innerHTML !== cur.answer.innerHTML)
      diff++;
  }
  ok('random streams equal', diff === 0, diff);
  const para = 'Some **words** with `code` in a paragraph that is quite normal, *really*.\n\n- one\n- two\n\n';
  const big = para.repeat(200);
  let cur = {
    text: '',
    settled: 0,
    tail: [],
    answer: el('div', { class: 'answer' }),
    session: {},
    reasoning: ''
  };
  active.box.append(cur.answer);
  for (let i = 0; i < big.length; i += 20) {
    cur.text += big.slice(i, i + 20);
    flushAnswer(cur);
  }
  cur.answer.remove();
  fire('stream-thinking', { turn, message: 'thin' });
  fire('stream-thinking', { turn, message: 'king' });
  flushAnswer(active.current);
  ok('reasoning shown', q('.reasoning').textContent === 'thinking');
  fire('stream-done', { turn });
  await wait(60);
  ok(
    'messages order',
    active.messages.map(m => m.role).join() === 'user,assistant',
    active.messages.map(m => m.role).join()
  );
  ok('saved with reasoning', M.saved.at(-1).messages[1].work.steps.some(s => s.reasoning === 'thinking'));

  // stop while waiting for the scan
  q('#customRefresh').disabled = false;
  document.dispatchEvent(new CustomEvent('studio:folder', { detail: '/A' }));
  q('#aiInput').value = 'second';
  sendAIMessage();
  await wait(20);
  stopStream();
  await wait(900);
  ok(
    'stopped: question before answer',
    active.messages.map(m => m.role).join() === 'user,assistant,user,assistant',
    active.messages.map(m => m.role).join()
  );

  // renderHr
  ok('---- is a line', el('div', {}, renderMarkdown('-----')).innerHTML === '<hr>');

  // custom sheet
  M.customDelay = 0;
  q('#aiCustomize').click();
  await wait(50);
  let cb = q('#customList input');
  cb.focus();
  cb.click();
  await wait(20);
  ok('checkbox keeps focus', document.activeElement.type === 'checkbox');
  M.readFail = true;
  const rule = qa('#customList .custom-item').find(x => x.textContent.includes('Rule'));
  [...rule.querySelectorAll('button')].pop().click();
  await wait(20);
  ok('read error shown', q('.custom-body').textContent.includes("Couldn't read it"));
  toggle_rule();
  await wait(20);
  ok('read error not sent', !(await studio.customContext(cb)).system.includes("Couldn't read"));
  M.readFail = false;
  q('#aiInput').value = '';
  renderSendButton();
  qa('#customList .slash')[0].click();
  ok(
    'slash button enables Send',
    !q('#aiSend').disabled && q('#aiInput').value === '/fix-it ',
    q('#aiInput').value
  );
  q('#aiCustomize').click();
  await wait(10);
  qa('#customKinds button').pop().click();
  ok('plugins drawn', q('.plugin-card') !== null, q('.plugin-card')?.textContent);
  q('#customDone').click();

  // explorer race
  M.dirDelay = { '/slow': 150 };
  studio.openFolder('/slow');
  await studio.openFolder('/fast');
  await wait(250);
  ok(
    'folder race',
    JSON.parse(localStorage.getItem('studio.prefs')).folder === '/fast',
    JSON.parse(localStorage.getItem('studio.prefs')).folder
  );
  studio.setSideView('explorer');
  const row = qa('.tree-row');
  row[1].click();
  row[2].click();
  await wait(30);
  ok(
    'one selected file',
    document.querySelectorAll('#fileTree [aria-current]').length === 1 &&
    q('#fileTree [aria-current]').textContent.includes('b.txt')
  );
  ok('file card', q('#fileCard').textContent.includes('Run'));
  row[0].focus();
  row[0].click();
  await wait(30);
  ok('tree focus kept', document.activeElement.textContent.includes('sub'));
  ok('selection kept on redraw', q('#fileTree [aria-current]').textContent.includes('b.txt'));

  // scm
  M.repo = {
    root: '/fast',
    branch: 'b',
    ahead: 1,
    behind: 0,
    no_commits: false,
    changes: [
      { path: 'x/a.lua', staged: null, unstaged: 'M' },
      { path: 'n.txt', staged: 'A', unstaged: null }
    ]
  };
  M.diff = 'diff --git a/a.lua b/a.lua\nindex 1..2\n--- a/a.lua\n+++ b/a.lua\n@@ -1,2 +1,2 @@\n ctx\n--- old comment\n+++ new\n\\ No newline';
  studio.setSideView('scm');
  await wait(50);
  const ta = q('#scmBody textarea');
  ta.focus();
  ta.value = 'hello world';
  ta.dispatchEvent(new Event('input'));
  ta.setSelectionRange(5, 5);
  dispatchEvent(new Event('focus'));
  await wait(50);
  const tb = q('#scmBody textarea');
  ok(
    'commit box keeps cursor',
    document.activeElement === tb && tb.selectionStart === 5 && tb.value === 'hello world',
    tb.selectionStart
  );
  ok(
    'commit hint',
    q('.scm-commit').textContent.includes('Commits the 1 staged file(s).'),
    q('.scm-commit').textContent
  );
  q('.scm-group:last-of-type .scm-file').click();
  await wait(40);
  ok(
    'diff shows "-- " lines',
    q('.diff-line.is-del')?.textContent === '2-- old comment' &&
    q('.diff-line.is-add')?.textContent.endsWith('++ new'),
    q('#diffBody').textContent
  );
  const st = q('[aria-label="Stage x/a.lua"]');
  st.focus();
  st.click();
  await wait(5);
  ok(
    'stage keeps focus',
    document.activeElement.getAttribute('aria-label')?.startsWith('Unstage'),
    document.activeElement.getAttribute('aria-label')
  );
  await wait(50);
  q('#diffClose').click();

  // terminal
  M.termDelay = 100;
  const before = M.terms;
  studio.newTerminal();
  for (let i = 0; i < 60 && M.terms === before; i++)
    await wait(50);
  await wait(200);
  ok("one new terminal", M.terms - before === 1, M.terms - before);
  {
    const n = document.querySelectorAll(".term-box").length;
    studio.newTerminal();
    for (let i = 0; i < 60 && document.querySelectorAll(".term-box").length === n; i++)
      await wait(10);
  }
  q("#termKill").click();
  await wait(200);
  ok('closed while starting: shell ended', calls.some(c => c[0] === 'term_close'));
  fire('term-output', { id: 1, data: btoa('hi\u00ff') });

  // menus
  q('#menu-view').click();
  await wait(5);
  const mi = [...q('#menu-view').nextSibling.querySelectorAll('.menu-item')].slice(1);
  ok(
    'menu built',
    mi.length === 12 &&
    mi[2].getAttribute('role') === 'menuitemradio' &&
    mi[2].getAttribute('aria-checked') === 'true' &&
    mi[2].firstChild.textContent === '●'
  );
  mi[0].focus();
  mi[0].dispatchEvent(new KeyboardEvent('keydown', { key: 's', bubbles: true }));
  ok(
    'type-ahead finds a checked item',
    document.activeElement.textContent.includes('Source control'),
    document.activeElement.textContent
  );
  document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));

  // connections tab shows app connected meanwhile
  studio.setPanelTab('log');
  M.tools.find(t => t.id === 'freecad').connected = true;
  await studio.refresh();
  studio.setPanelTab('connections');
  await wait(20);
  ok('connected app in picture', !!q('.map-app[data-app="freecad"]'));
  q('.map-app[data-app="freecad"]')?.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }));
  ok('connection menu', document.querySelectorAll('.task-menu').length === 1, q('.task-menu')?.textContent);
  document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
  ok('menu closed, focus back', !q('.task-menu') && document.activeElement.dataset.app === 'freecad');
  q('#taskbarToggle').click();
  outsideToo.add('freecad');
  const tk = taskButtons.get('freecad');
  tk.click();
  await wait(5);
  ok('task menu', q('.task-menu')?.textContent.includes('New window outside'), q('.task-menu')?.textContent);
  tk.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
  tk.click();
  await wait(5);
  ok('second click closes it', !q('.task-menu'));
  tk.click();
  await wait(5);
  q('.task-menu .menu-item').dispatchEvent(new KeyboardEvent('keydown', { key: 'End', bubbles: true }));
  document.body.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
  ok('click away closes it', !q('.task-menu'));

  // sizes, bridges filter, fields
  studio.setPanelSize('sidebar', 300);
  ok(
    'panel size',
    app.style.getPropertyValue('--sidebar-w') === '300px' &&
    q('.resizer[data-panel=sidebar]').getAttribute('aria-valuenow') === '300' &&
    app.style.getPropertyValue('--log-h') !== ''
  );

  // the list of bridges: a field puts its own apps first, a word leaves only the names with it
  const listed = (field, word) => {
    setDiscipline(field);
    q('#bridgeFilter').value = word;
    q('#bridgeFilter').dispatchEvent(new Event('input'));
    return qa('#toolList .tool').map(row => ['Blender', 'FreeCAD', 'KiCad'].find(name => row.textContent.startsWith(name))).join();
  };
  ok('all bridges, none picked', listed('none', '') === 'Blender,FreeCAD,KiCad', listed('none', ''));
  ok(
    'a field puts its apps first',
    listed('mechanical', '') === 'FreeCAD,Blender,KiCad',
    listed('mechanical', '')
  );
  ok('a word leaves the names with it', listed('none', 'c') === 'FreeCAD,KiCad', listed('none', 'c'));
  ok('a word looks in every field', listed('mechanical', 'c') === 'FreeCAD,KiCad', listed('mechanical', 'c'));

  // saved session
  M.chat = {
    messages: Array.from(
      { length: 60 },
      (_, i) => i % 2
        ? { role: 'assistant', content: 'a **b**', work: { label: 'x', outcome: 'done', steps: [] } }
        : { role: 'user', content: 'q', shown: 'q', files: [] }
    )
  };
  const s = makeSession({ id: 'old', title: 'Old' });
  sessions.set('old', s);
  q('#aiHistory').click();
  qa('.session-open').find(b => b.textContent.includes('Old')).click();
  await wait(30);
  ok(
    'saved session drawn',
    s.box.children.length === 60 && els.aiMessages.scrollTop > 0 && els.aiEmpty.hidden
  );
});
