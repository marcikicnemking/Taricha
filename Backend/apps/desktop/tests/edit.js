// The editor, undo, find and replace, Outline, Timeline, shortcuts and the text size.
test(async () => {
  const fs = {
    '/w': 1,
    '/w/p': 1,
    '/w/p/sub': 1,
    '/w/p/a.py': 'import bpy\nclass Arm:\n    def turn(self):\n        pass\ndef update(t):\n    speed = 1\n    return speed\n',
    '/w/p/b.md': '# One\ntext\n## Two\nspeed\n',
    '/w/p/c.stl': 'x',
    '/w/p/d.stl': 'x'
  };
  const bin = {}, old = {};
  let n = 0, stampOf = {};
  const st = p => stampOf[p] || 's0';
  const par = p => p.slice(0, p.lastIndexOf('/')) || '/', nm = p => p.split('/').pop();
  const did = [];
  const mv = (a, b) => {
    for (const k of Object.keys(fs))
      if (k === a || k.startsWith(a + '/')) {
        fs[b + k.slice(a.length)] = fs[k];
        delete fs[k];
      }
  };
  H.path_here = a => a.path;
  H.places = () => [{ name: 'Home', path: '/w' }];
  H.home_dir = () => '/w';
  H.list_dir = a => Object.keys(fs).filter(p => p !== a.path && par(p) === a.path).map(p => ({
    path: p,
    name: nm(p),
    is_dir: fs[p] === 1,
    size: 3
  }));
  H.file_info = a => ({
    path: a.path,
    name: nm(a.path),
    facts: [],
    notes: [],
    opens_in: '',
    runs: a.path.endsWith('.stl')
      ? [{ id: 7, tool: 'studio', verb: 'Save as STEP', makes: 'step', program: 'x' }]
      : []
  });
  H.file_starters = () => [];
  H.trash_ready = () => { };
  H.file_new = a => { const p = a.folder + '/' + a.name; fs[p] = ''; return p; };
  H.files_add = a => a.sources.map(s => {
    const p = a.folder + '/' + (fs[a.folder + '/' + nm(s)] ? nm(s).replace('.', ' (2).') : nm(s));
    fs[p] = fs[s];
    return p;
  });
  H.file_rename = a => { const p = par(a.path) + '/' + a.name; mv(a.path, p); return p; };
  H.file_move = a => { mv(a.path, a.to); return a.to; };
  H.file_move_into = a => { const p = a.folder + '/' + nm(a.path); mv(a.path, p); return p; };
  H.file_trash = a => { bin['b' + ++n] = fs[a.path]; delete fs[a.path]; return 'b' + n; };
  H.file_untrash = a => {
    if (!(a.from in bin))
      throw 'not there';
    fs[a.path] = bin[a.from];
    delete bin[a.from];
  };
  H.text_open = a => {
    if (!(a.path in fs))
      throw 'gone';
    if (a.path.endsWith('.stl'))
      throw nm(a.path) + " isn't a text file";
    return { text: fs[a.path], stamp: st(a.path) };
  };
  H.text_save = a => {
    if (a.seen && a.seen !== st(a.path))
      throw 'CHANGED';
    (old[a.path] ||= []).unshift({
      id: String(++n),
      at: Date.now() - n * 60000,
      what: 'Saved',
      by: '',
      text: fs[a.path]
    });
    fs[a.path] = a.text;
    return stampOf[a.path] = 's' + ++n;
  };
  H.text_stamps = a => a.paths.map(st);
  H.file_timeline = a => [...(old[a.path] || []), { id: 'git:abc1', at: 1e12, what: 'First', by: 'Me' }];
  H.version_text = a => a.id === 'git:abc1'
    ? 'old\ntext\n'
    : (old[a.path] || []).find(v => v.id === a.id).text;
  H.version_restore = a => {
    const v = (old[a.path] || []).find(v => v.id === a.id);
    const t = v ? v.text : 'old\ntext\n';
    const id = String(++n);
    (old[a.path] ||= []).unshift({
      id,
      at: Date.now(),
      what: 'Before another version was put back',
      by: '',
      text: fs[a.path]
    });
    fs[a.path] = t;
    stampOf[a.path] = 's' + ++n;
    return id;
  };
  H.replace_places = a => Object.keys(fs).filter(p => typeof fs[p] === 'string' &&
    fs[p].includes(a.find)).map(p => ({
      path: p,
      name: nm(p),
      count: fs[p].split(a.find).length - 1,
      lines: [[1, 'x ' + a.find]]
    }));
  H.replace_do = a => a.paths.map(p => {
    const id = String(++n);
    (old[p] ||= []).unshift({ id, at: Date.now(), what: 'r', by: '', text: fs[p] });
    fs[p] = fs[p].split(a.find).join(a.to);
    stampOf[p] = 's' + ++n;
    return { path: p, before: id };
  });
  H.run_file = a => { did.push('run ' + nm(a.path)); return RAN; };
  const D = () => q('dialog[open]');
  const row = x => qa('#fileTree .tree-row').find(r => r.querySelector('.tree-name').textContent === x);
  const key = (o, t = document.activeElement || document.body) => t.dispatchEvent(new KeyboardEvent('keydown', {
    bubbles: true,
    cancelable: true,
    code: /^[a-z]$/i.test(o.key) ? 'Key' + o.key.toUpperCase() : '',
    ...o
  }));
  const click = (e, o = {}) => e.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true, ...o }));
  const btn = (l, at = document) => [...at.querySelectorAll('button')].find(b => b.textContent.trim() === l);
  const send = async () => { btnOk().click(); await wait(120); };
  const btnOk = () => D().querySelector('form .primary');
  const menu = t => {
    qa('.menu-button').find(x => x.textContent === t).click();
    const l = qa('.menu-root .menu:not([hidden]) .menu-item');
    return l;
  };
  const text = () => q('.editor-text:not([hidden])');
  const list = id => [...document.querySelectorAll('#' + id + ' .tree-row')];
  const S = window.studio;
  if (document.readyState !== 'complete')
    await wait(300);
  await wait(900);
  await S.openFolder('/w/p');
  S.setSideView('explorer');
  await wait(150);

  // outline
  row('a.py').focus();
  click(row('a.py'));
  await wait(80);
  ok(
    'outline of a script',
    list('outlineList').map(r => r.textContent).join('|') === 'classArm|functionturn|functionupdate',
    list('outlineList').map(r => r.textContent).join('|')
  );
  list('outlineList')[2].click();
  await wait(80);
  ok(
    'outline opens the editor at the line',
    text() && text().value.slice(text().selectionStart, text().selectionEnd) === 'def update(t):'
  );
  ok(
    'editor beside the apps',
    $('stage').classList.contains('has-editor') &&
    $('editorView').offsetWidth > 250 &&
    q('.sheets-area').offsetWidth > 250,
    $('editorView').offsetWidth + ' ' + q('.sheets-area').offsetWidth
  );
  ok('line numbers', $('editorLines').textContent.split('\n').length === 8);

  // type, save
  text().setSelectionRange(text().value.length, text().value.length);
  document.execCommand('insertText', false, 'def more():');
  text().dispatchEvent(new Event('input'));
  await wait(300);
  ok('not saved yet shows', q('.editor-dot') && !$('editorSave').disabled);
  ok('outline follows typing', list('outlineList').length === 4, list('outlineList').length);
  key({ key: 's', ctrlKey: true }, text());
  await wait(100);
  ok('Ctrl+S saves', fs['/w/p/a.py'].endsWith('def more():') && !q('.editor-dot'));
  stampOf['/w/p/a.py'] = 'other';
  text().value += 'x';
  text().dispatchEvent(new Event('input'));
  S.editor.save();
  await wait(100);
  ok('another program changed it: asks', D() && D().textContent.includes('changed by another program'));
  btnOk().click();
  await wait(120);
  ok('saves mine', !D() && fs['/w/p/a.py'].endsWith('x') && !q('.editor-dot'));
  fs['/w/p/a.py'] = 'from outside speed speed Speed';
  stampOf['/w/p/a.py'] = 'o2';
  await S.editor.check();
  await wait(60);
  ok('shows what another program saved', text().value.startsWith('from outside'));

  // find, replace
  key({ key: 'f', ctrlKey: true }, text());
  ok('find opens', !$('editorFind').hidden && document.activeElement === $('findText'));
  $('findText').value = 'speed';
  $('findText').dispatchEvent(new Event('input'));
  ok('find counts', $('findCount').textContent === '1 of 3', $('findCount').textContent);
  $('findNext').click();
  ok('next', $('findCount').textContent === '2 of 3', $('findCount').textContent);
  $('replaceText').value = '$&v';
  $('replaceOne').click();
  ok('replace one, as typed', text().value === 'from outside speed $&v Speed', text().value);
  $('findCase').checked = true;
  $('replaceEvery').click();
  ok('replace all with capitals', text().value === 'from outside $&v $&v Speed', text().value);
  $('findClose').click();
  S.editor.save();
  await wait(80);

  // close with changes
  text().value += 'y';
  text().dispatchEvent(new Event('input'));
  S.editor.close();
  await wait(60);
  ok('close asks', D() && btn("Don't save", D()));
  btn("Don't save", D()).click();
  await wait(100);
  ok('closed', $('editorView').hidden && !fs['/w/p/a.py'].endsWith('y'));

  // timeline
  $('timelineFold').click();
  await wait(80);
  ok(
    'timeline',
    list('timelineList').length === 4 && list('timelineList').at(-1).textContent.includes('First'),
    list('timelineList').length
  );
  const before = fs['/w/p/a.py'];
  list('timelineList').at(-1).click();
  await wait(100);
  ok(
    'compare',
    !$('diffView').hidden &&
    document.querySelectorAll('.diff-line.is-del').length >= 1 &&
    q('.diff-line.is-add')
  );
  btn('Put this version back').click();
  await wait(120);
  ok('put back', fs['/w/p/a.py'] === 'old\ntext\n' && $('diffView').hidden);
  row('a.py').focus();
  key({ key: 'z', ctrlKey: true });
  await wait(120);
  ok('undo puts the other back', fs['/w/p/a.py'] === before);

  // several files
  row('c.stl').focus();
  click(row('c.stl'));
  click(row('d.stl'), { ctrlKey: true });
  ok('two picked', document.querySelectorAll('.is-marked').length === 2);
  click(row('a.py'));
  click(row('c.stl'), { shiftKey: true });
  ok(
    'shift picks between',
    document.querySelectorAll('.is-marked').length === 3,
    document.querySelectorAll('.is-marked').length
  );
  click(row('c.stl'));
  click(row('d.stl'), { ctrlKey: true });
  row('d.stl').focus();
  key({ key: 'x', ctrlKey: true });
  ok('cut shows', document.querySelectorAll('.is-cut').length === 2);
  click(row('sub'));
  await wait(60);
  row('sub').focus();
  key({ key: 'v', ctrlKey: true });
  await wait(200);
  ok(
    'moved into the folder',
    fs['/w/p/sub/c.stl'] && fs['/w/p/sub/d.stl'] && !fs['/w/p/c.stl'],
    Object.keys(fs).join()
  );
  key({ key: 'z', ctrlKey: true }, document.body);
  await wait(200);
  ok('undo the move', fs['/w/p/c.stl'] && fs['/w/p/d.stl'] && !fs['/w/p/sub/c.stl'] && row('c.stl'));
  key({ key: 'y', ctrlKey: true }, document.body);
  await wait(200);
  ok('redo the move', fs['/w/p/sub/d.stl']);
  key({ key: 'z', ctrlKey: true }, document.body);
  await wait(200);
  row('c.stl').focus();
  click(row('c.stl'));
  key({ key: 'c', ctrlKey: true });
  key({ key: 'v', ctrlKey: true });
  await wait(200);
  ok('copy beside itself', fs['/w/p/c (2).stl']);
  key({ key: 'z', ctrlKey: true }, document.body);
  await wait(200);
  ok('undo the copy', !fs['/w/p/c (2).stl']);
  row('c.stl').focus();
  click(row('c.stl'));
  click(row('d.stl'), { ctrlKey: true });
  key({ key: 'Delete' }, row('d.stl'));
  await wait(60);
  ok('delete two asks once', D().textContent.includes('Delete 2 files?'));
  await send();
  await wait(200);
  ok('both gone', !fs['/w/p/c.stl'] && !fs['/w/p/d.stl'] && !row('c.stl'));
  let m = menu('Edit');
  ok(
    'menu names the step',
    m[0].children[1].textContent === 'Undo: deleting 2 files',
    m[0].children[1].textContent
  );
  m[0].click();
  await wait(250);
  ok('undo the delete', fs['/w/p/c.stl'] && fs['/w/p/d.stl'] && row('d.stl'));
  row('c.stl').focus();
  click(row('c.stl'));
  click(row('d.stl'), { ctrlKey: true });
  m = menu('File');
  m.find(x => x.children[1].textContent === 'Convert to…').click();
  await wait(100);
  ok('convert two', D().textContent.includes('Convert 2 files'));
  await send();
  await wait(700);
  ok('both run', did.join() === 'run c.stl,run d.stl', did.join());
  row('b.md').focus();
  key({ key: 'F2' }, row('b.md'));
  await wait(60);
  D().querySelector('input').value = 'notes.md';
  await send();
  await wait(100);
  ok('renamed', fs['/w/p/notes.md']);
  key({ key: 'z', ctrlKey: true }, document.body);
  await wait(150);
  ok('undo the rename', fs['/w/p/b.md'] && !fs['/w/p/notes.md']);

  // replace in all files
  key({ key: 'h', ctrlKey: true, shiftKey: true });
  await wait(60);
  const inp = D().querySelectorAll('input[type=text]');
  inp[0].value = '$&v';
  inp[0].dispatchEvent(new Event('input'));
  inp[1].value = 'fast';
  await wait(400);
  ok(
    'shows what will change',
    D().textContent.includes('2 places in 1 files') || D().textContent.includes('places in'),
    D().textContent.slice(0, 200)
  );
  await send();
  for (let i = 0; i < 40 && D(); i++)
    await wait(50);
  ok('replaced', fs['/w/p/a.py'].includes('fast fast'), fs['/w/p/a.py']);
  key({ key: 'z', ctrlKey: true }, document.body);
  await wait(150);
  ok(
    'undo replace',
    fs['/w/p/a.py'] === before,
    JSON.stringify([
      fs['/w/p/a.py'],
      before,
      !!D(),
      document.activeElement.outerHTML.slice(0, 90),
      $('statusMessage')?.textContent,
      q('.status')?.textContent,
      JSON.stringify(calls.slice(-6))
    ])
  );

  // a text box keeps its own keys
  $('fileSearch').focus();
  const e = new KeyboardEvent('keydown', {
    key: 'z',
    code: 'KeyZ',
    ctrlKey: true,
    bubbles: true,
    cancelable: true
  });
  $('fileSearch').dispatchEvent(e);
  ok('text keeps Ctrl+Z', !e.defaultPrevented);

  // moving an app
  row('a.py').focus();
  free = { blender: { x: 0, y: 0, w: 400, h: 300 } };
  S.settled();
  setTimeout(() => { });
  free.blender = { x: 50, y: 0, w: 400, h: 300 };
  savePrefs({ free });
  m = menu('Edit');
  ok(
    'moving an app is a step',
    m[0].children[1].textContent === 'Undo: moving an app',
    m[0].children[1].textContent
  );
  m[0].click();
  await wait(80);
  ok('it goes back', free.blender.x === 0);
  m = menu('Edit');
  ok('and can be done again', m[1].children[1].textContent === 'Redo: moving an app');
  m[1].click();
  await wait(60);
  ok('done again', free.blender.x === 50);

  // command search
  key({ key: 'P', ctrlKey: true, shiftKey: true }, document.body);
  await wait(60);
  ok('command search', D() && D().classList.contains('palette'));
  const p = D().querySelector('input');
  p.value = 'zip';
  p.dispatchEvent(new Event('input'));
  ok(
    'finds zip',
    D().querySelector('li').textContent.startsWith('Pack as a ZIP'),
    D().querySelector('li').textContent
  );
  p.value = 'source control';
  p.dispatchEvent(new Event('input'));
  key({ key: 'Enter' }, p);
  await wait(60);
  ok('Enter runs it', !D() && state.layout.side === 'scm');

  // settings
  key({ key: ',', ctrlKey: true }, document.body);
  await wait(60);
  ok('settings', D() && D().id === 'settingsDialog');
  const sz = $('setText');
  sz.value = '1.3';
  sz.dispatchEvent(new Event('change'));
  ok(
    'larger text',
    getComputedStyle(document.documentElement).getPropertyValue('--text-md').trim() === '17px',
    getComputedStyle(document.documentElement).getPropertyValue('--text-md')
  );
  sz.value = '1';
  sz.dispatchEvent(new Event('change'));
  D().querySelectorAll('input[name=setResize]')[1].click();
  ok('resize choice', prefs.sizing === 'shared');
  setSizing('free');
  $('settingsDialog').close();

  // own keys
  menu('Help').find(x => x.textContent.includes('Keyboard shortcuts')).click();
  await wait(60);
  const kb = id => $('shortcutKeys').querySelector('[data-key="' + id + '"]');
  kb('ai').click();
  key({ key: 'B', code: 'KeyB', ctrlKey: true }, kb('ai'));
  ok(
    'a taken key is refused',
    $('shortcutSays').textContent.includes('already used'),
    $('shortcutSays').textContent
  );
  kb('ai').click();
  key({ key: 'k' }, kb('ai'));
  ok('a letter alone is refused', $('shortcutSays').textContent.includes('typing'));
  kb('ai').click();
  key({ key: 'K', code: 'KeyK', ctrlKey: true }, kb('ai'));
  ok('own key kept', prefs.keys.ai === 'Ctrl+K' && kb('ai').textContent === 'Ctrl+K');
  $('shortcutsDialog').close();
  const was = state.layout.ai;
  key({ key: 'k', ctrlKey: true }, document.body);
  ok('own key works', state.layout.ai !== was);
  key({ key: 'A', ctrlKey: true, shiftKey: true }, document.body);
  ok('the old one no longer', state.layout.ai !== was);
  key({ key: 'л', code: 'KeyK', ctrlKey: true }, document.body);
  ok('also on a Cyrillic keyboard', state.layout.ai === was);
  $('shortcutReset').click();
  ok('set all back', !Object.keys(prefs.keys).length);

  // drafts
  await S.editor.open('/w/p/b.md');
  text().value += 'draft';
  text().dispatchEvent(new Event('input'));
  await wait(600);
  ok('unsaved text is kept', localStorage.getItem('studio.drafts').includes('draft'));
  ok('no errors', errs.filter(x => !/ResizeObserver/.test(x)).length === 0, errs.join(' | ').slice(0, 400));
});
