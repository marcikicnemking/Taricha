// The File menu and the Explorer: new, copy, rename, delete, undo, search, ZIP and dropped files.
test(async () => {
  // a small file system
  const fs = {
    '/w': 1,
    '/w/p': 1,
    '/w/p/sub': 1,
    '/w/p/a.stl': 'x',
    '/w/p/b.py': 'y',
    '/w/p/sub/c.txt': 'gear',
    '/w/z.txt': 'z',
    '/w/q': 1
  };
  const par = p => p.slice(0, p.lastIndexOf('/')) || '/', nm = p => p.split('/').pop();
  const did = [];
  const act = n => { did.push(n); };
  H.path_here = a => a.path;
  H.places = () => [{ name: 'Home', path: '/w' }];
  H.home_dir = () => '/w';
  H.list_dir = a => {
    if (fs[a.path] !== 1)
      throw Error('no such folder');
    return Object.keys(fs).filter(p => p !== a.path && par(p) === a.path).map(p => ({
      path: p,
      name: nm(p),
      is_dir: fs[p] === 1,
      size: 3
    }));
  };
  H.file_info = a => ({
    path: a.path,
    name: nm(a.path),
    kind: 'File',
    facts: [],
    notes: [],
    opens_in: [],
    runs: a.path.endsWith('.stl')
      ? [
        { id: 7, tool: 'studio', verb: 'Save as STEP', makes: 'step', program: 'the Studio' },
        { id: 8, tool: 'blender', verb: 'Export GLB', makes: 'glb', program: null }
      ]
      : []
  });
  H.file_starters = () => [
    { id: 'cube', app: 'blender', label: 'A cube that turns', file: 'spinning_cube.py' },
    { id: 'table', app: '', label: 'A table', file: 'table.csv' }
  ];
  H.file_new = a => {
    const p = a.folder + '/' + a.name;
    if (fs[p])
      throw a.name + ' is there already. Choose another name';
    fs[p] = 'new';
    act('new ' + a.name + ' ' + a.starter);
    return p;
  };
  H.folder_new = a => { const p = a.folder + '/' + a.name; fs[p] = 1; return p; };
  H.project_new = a => { const p = a.parent + '/' + a.name; fs[p] = 1; fs[p + '/models'] = 1; return p; };
  H.scm_init = a => act('git ' + a.path);
  H.files_add = a => {
    act('add ' + a.sources.join());
    return a.sources.map(s => { const p = a.folder + '/' + nm(s); fs[p] = fs[s] || 'dropped'; return p; });
  };
  H.file_copy = a => { const p = a.path.replace(/(\.\w+)?$/, ' (2)$1'); fs[p] = 'copy'; return p; };
  H.file_rename = a => {
    const p = par(a.path) + '/' + a.name;
    fs[p] = fs[a.path];
    delete fs[a.path];
    return p;
  };
  H.trash_ready = () => act('ready');
  H.file_trash = async (a) => {
    await wait(300);
    if (M.refuse)
      throw 'It is open in an app';
    delete fs[a.path];
  };
  H.file_reveal = a => act('show ' + a.path);
  H.path_text = a => 'C:' + a.path.replace(/\//g, '\\');
  H.project_zip = () => {
    fs['/w/p/p.zip'] = 'z';
    return { path: '/w/p/p.zip', files: 3, size: 99, left_out: ['.env'] };
  };
  H.run_file = a => { act('run ' + a.id + ' ' + a.path); return RAN; };
  H.file_search = a => { M.find = a.text; return 5; };
  H.file_search_more = a => a.from
    ? { hits: [], done: true, looked: 3, cut: false }
    : {
      hits: [{ path: '/w/p/sub/c.txt', name: 'c.txt', is_dir: false, size: 3, line: 1, text: 'gear' }],
      done: false,
      looked: 1,
      cut: false
    };
  const D = () => q('dialog[open]');
  const names = () => qa('#fileTree .tree-name').map(x => x.textContent).join();
  const row = n => qa('#fileTree .tree-row').find(r => r.querySelector('.tree-name').textContent === n);
  const menu = () => {
    const b = qa('.menu-button').find(x => x.textContent === 'File');
    b.click();
    return qa('.menu:not([hidden]) .menu-item');
  };
  const pick = l => {
    const i = menu().find(x => x.children[1].textContent === l);
    if (!i || i.disabled) {
      ok('menu item ' + l, false);
      return;
    }
    i.click();
  };
  const send = async () => { D().querySelector('form:last-of-type').requestSubmit(); await wait(80); };
  const key = (o, t = document) => t.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...o }));
  await wait(900);
  localStorage.clear();
  prefs.recent = [];
  prefs.folder = '';
  state.explorer.root = null;
  renderExplorer();
  let it = menu();
  ok(
    'without a folder, only what works',
    it.filter(x => !x.disabled).map(x => x.children[1].textContent).join('|') === 'New project…|Open folder…|Exit',
    it.filter(x => !x.disabled).map(x => x.children[1].textContent).join('|')
  );
  key({ key: 'Escape' }, document.activeElement);
  key({ key: 'o', ctrlKey: true });
  await wait(100);
  ok('the chooser opens', D()?.textContent.includes('Choose a folder'), D()?.textContent.slice(0, 80));
  const inPick = n => [...D().querySelectorAll('.pick-list .tree-row')].find(r => r.textContent.includes(n));
  ok('folders only', inPick('p') && !inPick('z.txt'));
  inPick('p').click();
  await wait(60);
  D().querySelector('.conn-foot .primary').click();
  await wait(150);
  ok(
    'folder opened',
    state.explorer.root === '/w/p' && names().includes('a.stl'),
    state.explorer.root + ' ' + q('.inline-error')?.textContent + ' ' + JSON.stringify([...state.explorer.listings]) + calls.slice(-6).map(x => JSON.stringify(x))
  );
  row('a.stl').click();
  await wait(60);
  key({ key: 'n', ctrlKey: true });
  await wait(80);
  ok(
    'new file, name chosen',
    D().querySelector('input').value === 'new.py' && document.activeElement === D().querySelector('input')
  );
  D().querySelector('input').value = 'b.py';
  await send();
  ok('taken name: said, window stays', D()?.querySelector('.inline-error').textContent.includes('already'));
  D().querySelector('input').value = 'mine';
  await send();
  ok(
    'made and chosen',
    !D() &&
    names().includes('mine.py') &&
    state.explorer.selected.name === 'mine.py' &&
    Boolean(row('mine.py')),
    names()
  );
  pick('New from a template…');
  await wait(80);
  const sel = D().querySelector('select');
  ok(
    'templates by app',
    sel.value === '=cube' && D().querySelector('input').value === 'spinning_cube.py',
    sel.value
  );
  await send();
  ok('template made', did.includes('new spinning_cube.py cube'));
  pick('New folder…');
  await wait(50);
  D().querySelector('input').value = 'parts';
  await send();
  ok('new folder', names().includes('parts'));
  pick('Add files…');
  await wait(120);
  D().querySelector('.pick-bar input').value = '/w';
  D().querySelector('.pick-bar').requestSubmit();
  await wait(80);
  inPick('z.txt').click();
  ok('add says how many', D().querySelector('.conn-foot .primary').textContent === 'Add 1');
  D().querySelector('.conn-foot .primary').click();
  await wait(150);
  ok('added', names().includes('z.txt') && did.includes('add /w/z.txt'), names());
  row('b.py').click();
  await wait(50);
  pick('Duplicate');
  await wait(120);
  ok('duplicate', names().includes('b (2).py'), names());
  row('b.py').focus();
  key({ key: 'F2' }, row('b.py'));
  await wait(50);
  let i = D().querySelector('input');
  ok('rename marks the name', i.value.slice(i.selectionStart, i.selectionEnd) === 'b');
  i.value = 'c.py';
  await send();
  ok('renamed', names().includes('c.py') && !names().split(',').includes('b.py'), names());
  row('c.py').focus();
  key({ key: 'Delete' }, row('c.py'));
  await wait(50);
  ok('asks first', fs['/w/p/c.py'] && D().textContent.includes('recycle bin'));
  D().querySelector('.primary').click();
  await wait(60);
  ok('gone at once', !names().split(',').includes('c.py'));
  await wait(400);
  ok('and deleted', !fs['/w/p/c.py']);
  M.refuse = 1;
  row('z.txt').focus();
  key({ key: 'Delete' }, row('z.txt'));
  await wait(50);
  D().querySelector('.primary').click();
  await wait(500);
  ok(
    'refused: back in the list, says why',
    names().includes('z.txt') && document.body.textContent.includes('It is open in an app')
  );
  row('a.stl').click();
  await wait(80);
  pick('Convert to…');
  await wait(80);
  ok(
    'convert list',
    D().querySelectorAll('input[type=radio]').length === 1 && D().textContent.includes('GLB with Blender'),
    D().textContent
  );
  await send();
  ok('converts', did.includes('run 7 /w/p/a.stl'), did.join());
  row('z.txt').click();
  await wait(60);
  pick('Convert to…');
  await wait(80);
  ok('nothing to convert to: says so', D().textContent.includes('no conversion'));
  await send();
  const r = row('a.stl').getBoundingClientRect();
  row('a.stl').dispatchEvent(new MouseEvent('contextmenu', {
    bubbles: true,
    cancelable: true,
    button: 2,
    clientX: r.x + 20,
    clientY: r.y + 5
  }));
  await wait(30);
  const pm = qa('.task-menu .menu-item');
  ok('right-click menu', pm.length === 11, pm.map(x => x.textContent).join('|'));
  pm.find(x => x.textContent.includes('Show in')).click();
  await wait(40);
  ok('shows it', did.includes('show /w/p/a.stl'));
  pick('Pack as a ZIP');
  await wait(120);
  ok('packed', names().includes('p.zip') && document.body.textContent.includes('Left out'), names());
  key({ key: 'f', ctrlKey: true, shiftKey: true });
  ok('search has the cursor', document.activeElement === $('fileSearch'));
  $('fileSearch').value = 'gear';
  $('fileSearch').dispatchEvent(new Event('input'));
  await wait(250);
  ok(
    'found',
    $('fileTree').hidden &&
    $('fileResults').textContent.includes('Line 1: gear') &&
    $('fileResults').textContent.includes('1 found'),
    $('fileResults').textContent
  );
  $('fileResults').querySelector('.tree-row').click();
  await wait(50);
  ok('a hit is the chosen file', state.explorer.selected.path === '/w/p/sub/c.txt');
  key({ key: 'Escape' }, $('fileSearch'));
  await wait(30);
  ok('Esc: the files again', !$('fileTree').hidden && $('fileResults').hidden);
  pick('New project…');
  await wait(80);
  const f = D().querySelectorAll('input');
  f[0].value = 'Robot';
  ok('beside this one', f[1].value === '/w', f[1].value);
  f[2].checked = true;
  await send();
  await wait(150);
  ok(
    'project open, with versions',
    state.explorer.root === '/w/Robot' && did.includes('git /w/Robot'),
    did.at(-1)
  );
  it = menu();
  ok('recent folder', it.some(x => x.children[1].textContent === 'p'), prefs.recent.join());
  it.find(x => x.children[1].textContent === 'p').click();
  await wait(120);
  ok('back in it', state.explorer.root === '/w/p');
  const s = devicePixelRatio;
  row('sub').scrollIntoView();
  const q0 = row('sub').getBoundingClientRect();
  fire('tauri://drag-drop', { paths: ['/w/x.txt'], position: { x: (q0.x + 20) * s, y: (q0.y + 5) * s } });
  await wait(150);
  ok('dropped into the folder', !!fs['/w/p/sub/x.txt']);
  fire('tauri://drag-drop', { paths: ['/w/no.txt'], position: { x: 1000 * s, y: 300 * s } });
  await wait(60);
  ok('dropped elsewhere: nothing', !did.includes('add /w/no.txt'));
  ok('no window or popup left', !D() && !q('.task-menu'));
});
