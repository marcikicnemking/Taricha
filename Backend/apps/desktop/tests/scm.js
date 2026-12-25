// Source control: what changed inside an app's file, backups left out, and very long lists.
test(async () => {
  const cv = document.createElement('canvas');
  cv.width = 160;
  cv.height = 120;
  const pic = c => {
    const g = cv.getContext('2d');
    g.fillStyle = '#222';
    g.fillRect(0, 0, 160, 120);
    g.fillStyle = c;
    g.fillRect(40, 30, 60, 60);
    return cv.toDataURL();
  };
  const calls = [];
  let changes = [
    { path: 'scene.blend', staged: null, unstaged: 'M' },
    { path: 'new.kra', staged: null, unstaged: '?' },
    { path: 'map.qgs', staged: null, unstaged: 'M' },
    { path: 'thing.sldprt', staged: null, unstaged: 'M' },
    { path: 'scene.blend1', staged: null, unstaged: '?' },
    { path: 'notes.md', staged: null, unstaged: 'M' }
  ];
  const files = [
    'scene.blend',
    'new.kra',
    'map.qgs',
    'thing.sldprt',
    'notes.md'
  ].map(n => ({ path: '/w/p/' + n, name: n, is_dir: false, size: 9 }));
  H.path_here = a => a.path;
  H.home_dir = () => '/w';
  H.places = () => [];
  H.list_dir = a => a.path === '/w/p' ? [...files] : [];
  H.file_info = a => ({ path: a.path, name: a.path.split('/').pop(), facts: [], notes: [], runs: [] });
  H.scm_status = () => ({
    root: '/w/p',
    branch: 'main',
    upstream: null,
    ahead: 0,
    behind: 0,
    no_commits: false,
    changes
  });
  H.scm_log = () => [{ hash: 'abc1234', author: 'Me', when: '1 hour ago', subject: 'First' }];
  H.scm_diff = a => {
    const bin = !/md$|qgs$/.test(a.path);
    return {
      diff: bin ? '' : '@@ -1 +1 @@\n-a\n+b\n',
      binary: bin,
      old_size: 9,
      new_size: 9,
      truncated: false
    };
  };
  const base = {
    kind: '',
    facts: [],
    parts: [],
    same: 0,
    old_picture: null,
    new_picture: null,
    old_size: 571908,
    new_size: 618154
  };
  const cmp = p => /blend$/.test(p)
    ? {
      ...base,
      kind: 'Blender file',
      facts: [['Objects', '3', '4'], ['Materials', '1', '1']],
      parts: [
        { name: 'Sphere', how: 'added', was: '', now: 'at 0, 3, 0, 482 points' },
        { name: 'Cube', how: 'changed', was: 'at 0, 0, 0, 8 points', now: 'at 2, 0, 0, 8 points' },
        { name: 'Arm', how: 'changed', was: 'at 0, 0, 0', now: 'at 0, 0, 0' },
        { name: 'Light', how: 'removed', was: 'at 4, 1, 5', now: '' }
      ],
      same: 1,
      old_picture: pic('#888'),
      new_picture: pic('#e8872b')
    }
    : /kra$/.test(p)
      ? {
        ...base,
        facts: [['Layers', null, '2']],
        old_size: null,
        parts: [{ name: 'Ink', how: 'added', was: '', now: 'hidden' }],
        new_picture: pic('#5af')
      }
      : /qgs$/.test(p) ? { ...base, same: 3, facts: [['Layers', '3', '3']] } : base;
  H.scm_compare = a => { calls.push('cmp ' + a.path); return cmp(a.path); };
  H.version_compare = a => cmp(a.path);
  H.scm_skip_backups = () => { changes = changes.filter(c => !/1$/.test(c.path)); };
  H.version_copy = a => {
    calls.push(a.path + ' ' + a.id);
    const p = a.path.replace('.', ' (older).');
    files.push({ path: p, name: p.split('/').pop(), is_dir: false, size: 9 });
    return p;
  };
  H.open_file = () => 'Blender';
  H.file_trash = a => { files.splice(files.findIndex(f => f.path === a.path), 1); return 'b'; };
  H.trash_ready = () => { };
  H.file_timeline = () => [{ id: 'git:abc1234', at: 1e12, what: 'First', by: 'Me' }];
  H.version_text = () => null;
  H.text_open = () => { throw 'no'; };
  const S = window.studio,
    body = () => $('diffBody'),
    pick = async (n) => {
      qa('.scm-file').find(b => b.querySelector('.scm-name').textContent === n).click();
      await wait(150);
    };
  const btn = (l, at = document) => [...at.querySelectorAll('button')].find(b => b.textContent.trim() === l);
  if (document.readyState !== 'complete')
    await wait(300);
  await wait(900);
  await S.openFolder('/w/p');
  S.setSideView('scm');
  await wait(300);
  await pick('scene.blend');
  const li = [...body().querySelectorAll('.cmp-parts li')].map(l => l.textContent);
  ok(
    'parts',
    li.length === 4 &&
    li[1] === 'Cubechangedat 0, 0, 0, 8 points → at 2, 0, 0, 8 points' &&
    li[2].includes('something else'),
    li.join('|')
  );
  ok(
    'pictures',
    [...body().querySelectorAll('figcaption')].map(f => f.textContent).join() === 'Before,Now' &&
    [...body().querySelectorAll('img')].every(i => i.alt && i.naturalWidth)
  );
  ok(
    'facts',
    body().querySelector('.is-changed').textContent === '3 → 4' && body().textContent.includes('File size')
  );
  btn('Open the older version').click();
  await wait(250);
  ok(
    'older version opened',
    calls.includes('/w/p/scene.blend git:abc1234') &&
    $('statusMessage', '') !== 0 &&
    document.body.textContent.includes('Opening scene (older).blend in Blender')
  );
  document.activeElement.blur();
  document.body.dispatchEvent(new KeyboardEvent('keydown', {
    key: 'z',
    code: 'KeyZ',
    ctrlKey: true,
    bubbles: true
  }));
  await wait(250);
  ok('undo takes the copy away', !files.some(f => f.name.includes('older')));
  await pick('new.kra');
  ok(
    'new file',
    body().textContent.includes('In this new file') &&
    !btn('Open the older version') &&
    body().querySelector('figcaption').textContent === 'New file'
  );
  await pick('map.qgs');
  ok(
    'same parts and lines',
    body().textContent.includes('All 3 parts are the same') && body().querySelector('.diff-lines .is-add')
  );
  await pick('thing.sldprt');
  ok('unknown file', body().textContent.includes("can't look inside") && !!btn('Open the older version'));
  const n = calls.length;
  await pick('notes.md');
  ok(
    'text as before',
    !body().querySelector('.diff-compare') && body().querySelector('.is-add') && calls.length === n
  );
  ok(
    'kinds',
    qa('.scm-kind').map(k => k.textContent).join().startsWith('Blender,Krita,QGIS,SolidWorks')
  );
  ok(
    'backup line',
    q('.scm-backups').textContent.includes('1 of these files is a backup')
  );
  btn('Leave out backups').click();
  await wait(250);
  ok(
    'backups left out',
    !q('.scm-backups') && document.querySelectorAll('.scm-row').length === 5
  );
  S.setSideView('explorer');
  await wait(200);
  if ($('timelineFold').getAttribute('aria-expanded') !== 'true')
    $('timelineFold').click();
  qa('#fileTree .tree-row').find(r => r.textContent.includes('scene.blend')).click();
  await wait(250);
  q('#timelineList button').click();
  await wait(200);
  ok(
    'timeline of an app file',
    body().querySelectorAll('.cmp-parts li').length === 4 &&
    !!btn('Put this version back') &&
    !!btn('Open the older version')
  );
  changes = Array.from(
    { length: 60000 },
    (_, i) => ({ path: 'case/f' + i + '.foam', staged: null, unstaged: '?' })
  );
  S.setSideView('scm');
  await wait(300);
  $('scmRefresh').click();
  await wait(400);
  ok(
    '60000 files',
    document.querySelectorAll('.scm-row').length === 300 &&
    q('.scm-group').textContent.includes('And 59,700 more'),
    document.querySelectorAll('.scm-row').length
  );
});
