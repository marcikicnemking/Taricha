// Taricha — Source Control view and diff viewer.
// Git runs in the Rust core (scm_* commands); this file only draws and asks.
// Uses helpers from state.js: $, el, redraw, svgIcon, invoke, errText, state,
// prefs, formatSize, showStatus, addLocalLog, setSideView.

(function () {
  const S = window.studio;
  const scm = {
    folder: null,      // the folder asked about (Explorer's root)
    repo: undefined,   // RepoStatus | null (not a repo) | undefined (not asked yet)
    error: '',
    loading: false,
    busy: false,
    acts: 0,           // counts what was staged, unstaged or discarded
    queue: Promise.resolve(),
    log: [],
    open: null,        // { path, staged } shown in the diff viewer
    confirmDiscard: null,
  };

  /*── What a file is, for this app: the tool that opens it, or its kind ──*/
  const FILE_TOOLS = [
    [/\.blend\d*$/i, 'Blender'], [/\.fcstd\d*$/i, 'FreeCAD'], [/\.kicad_(pcb|sch|pro|sym|mod|wks)$/i, 'KiCad'],
    [/\.kra$/i, 'Krita'], [/\.sla$/i, 'Scribus'], [/\.ardour$/i, 'Ardour'], [/\.(val|vit|sm2d)$/i, 'Seamly2D'],
    [/\.(qgz|qgs)$/i, 'QGIS'], [/\.(tscn|tres|godot)$/i, 'Godot'], [/\.(kdenlive|otio)$/i, 'Kdenlive'],
    [/\.ntp$/i, 'Natron'], [/\.mmpz?$/i, 'LMMS'], [/\.(sldprt|sldasm|slddrw)$/i, 'SolidWorks'], [/\.f3d$/i, 'Fusion 360'],
    [/\.dwg$/i, 'AutoCAD'], [/\.(pcbdoc|schdoc|prjpcb)$/i, 'Altium'], [/\.(mat|slx|mlx)$/i, 'MATLAB'],
    [/\.(ma|mb)$/i, 'Maya'], [/\.(rvt|rfa)$/i, 'Revit'], [/\.drp$/i, 'Resolve'], [/\.zprj$/i, 'CLO 3D'],
    [/\.ai$/i, 'Illustrator'], [/\.(inp|frd)$/i, 'CalculiX'], [/\.(cir|spice)$/i, 'ngspice'], [/\.mo$/i, 'OpenModelica'],
    [/\.(dwsim|dwxmz?l?)$/i, 'DWSIM'], [/\.(lmp|lammps)$/i, 'LAMMPS'],
    [/\.xcf$/i, 'GIMP'], [/\.mlt$/i, 'Shotcut'], [/\.slvs$/i, 'SolveSpace'], [/\.scad$/i, 'OpenSCAD'], [/\.aup3$/i, 'Audacity'],
    [/\.(mscz|mscx|mxl|musicxml)$/i, 'MuseScore'], [/\.lpp$/i, 'LibrePCB'], [/\.hprj$/i, 'Horizon EDA'], [/\.(cml|mol|xyz)$/i, 'Avogadro'],
    [/\.comm$/i, 'code_aster'], [/\.tcl$/i, 'OpenSees'], [/\.sch$/i, 'Qucs-S'], [/\.(sce|sci)$/i, 'Scilab'], [/\.m$/i, 'Octave or MATLAB'],
    [/\.sam$/i, 'NREL SAM'], [/\.su2$/i, 'SU2'], [/\.ipynb$/i, 'Jupyter'], [/\.fig$/i, 'Figma'], [/\.penpot$/i, 'Penpot'], [/\.(launch|urdf|xacro)$/i, 'ROS 2'],
    [/\.prefab$/i, 'O3DE'], [/\.(scn\.)?ron$/i, 'Bevy'], [/\.(doc|xls|ppt)[xm]?$/i, 'Office'], [/\.(odt|ods|odp)$/i, 'LibreOffice'],
  ];
  const FILE_KINDS = [
    [/\.(step|stp|iges|igs|brep|sat)$/i, 'CAD model'], [/\.(stl|obj|3mf|fbx|gltf|glb|ply|usdz?)$/i, '3D mesh'],
    [/\.dxf$/i, 'Drawing'], [/\.svg$/i, 'Vector image'], [/\.ifc$/i, 'BIM model'],
    [/\.(gbr|gtl|gbl|gts|gbs|gto|gbo|gm1|drl|xln)$/i, 'PCB fabrication'], [/\.(gcode|nc|ngc)$/i, 'Toolpath'],
    [/\.(png|jpe?g|webp|gif|tiff?|exr|hdr|psd)$/i, 'Image'], [/\.pdf$/i, 'PDF'],
    [/\.(wav|mp3|flac|ogg|aiff?)$/i, 'Audio'], [/\.(mp4|mov|mkv|webm|avi)$/i, 'Video'],
    [/\.(toml|ya?ml|json|ini|cfg)$/i, 'Settings'],
  ];
  function fileTool(path) { const m = FILE_TOOLS.find(([re]) => re.test(path)); return m ? m[1] : null; }
  function fileKind(path) {
    const tool = fileTool(path);
    if (tool) return tool;
    const m = FILE_KINDS.find(([re]) => re.test(path));
    return m ? m[1] : null;
  }

  // Files the core can tell the parts of; it says so in formats/src/look.rs and inspect.rs.
  const LOOKS = /\.(blend|fcstd|kra|ora|qg[sz]|kicad_(pcb|sch)|tscn|3mf|xls[xm]|stl|obj|dxf|step|stp|ifc|gbr|ger|g[tb][lso]|gko|gm1|svg|gcode|wav|csv|xyz|sla|xcf|mlt|kdenlive|png|jpe?g|gif|webp)$/i;
  S.looksInside = (path) => LOOKS.test(path);
  // The ones apps make most; the whole list is LEFT_OUT in scm.rs.
  const BACKUP = /(\.blend\d+|\.fcstd\d+|\.fcbak|~|\.bak|\.kicad_prl|\.dwl2?|\.sv\$|\.\d{4}\.r(vt|fa))$|(^|\/)([^/]*-backups|__pycache__|node_modules)\//i;

  const STATUS_NAME = { M: 'Modified', A: 'Added', D: 'Deleted', R: 'Renamed', C: 'Copied', U: 'Conflict', T: 'Type changed', '?': 'Untracked' };
  const letterShown = (c) => (c === '?' ? 'U' : c);
  const baseName = (p) => p.split('/').filter(Boolean).pop() || p;   // a new folder ends in /
  const dirName = (p) => { const i = p.replace(/\/$/, '').lastIndexOf('/'); return i < 0 ? '' : p.slice(0, i); };

  /*── Loading ──*/
  function currentFolder() { return state.explorer.root || prefs.folder || null; }

  async function refreshScm({ quiet = false } = {}) {
    const folder = currentFolder();
    scm.folder = folder;
    if (!folder) { scm.repo = undefined; render(); return; }
    scm.loading = !quiet;
    // The list that is there stays until git answers: drawing it again holds up the panel.
    if (scm.repo && !scm.error) $('scmRefresh').disabled = scm.loading; else render();
    try {
      const asked = scm.acts;
      const [repo, log] = await Promise.all([invoke('scm_status', { path: folder }), invoke('scm_log', { root: folder }).catch(() => [])]);
      // Something was staged or another folder opened meanwhile: that shows by itself.
      if (asked !== scm.acts || scm.folder !== folder) { scm.loading = false; return; }
      scm.repo = repo;
      scm.error = '';
      scm.log = repo ? log : [];
    } catch (e) {
      if (scm.folder !== folder) return;
      scm.error = errText(e);
    }
    scm.loading = false;
    render();
    if (scm.open && scm.repo) {
      const still = scm.repo.changes.some((c) => c.path === scm.open.path && (scm.open.staged ? c.staged : c.unstaged));
      if (still) showDiff(scm.open.path, scm.open.staged, { keepScroll: true }); else closeDiff();
    }
  }

  async function act(cmd, args, done) {
    if (scm.busy) return;
    const { root } = scm.repo;   // another folder may be opened while this waits
    scm.busy = true;
    render();
    await scm.queue; // what was just staged goes in first
    try {
      const result = await invoke(cmd, { root, ...args });
      if (done) done(result);
    } catch (e) {
      showStatus(errText(e), true);
      addLocalLog('Source control', cmd.replace('scm_', ''), `error: ${errText(e)}`);
    }
    scm.busy = false;
    await refreshScm({ quiet: true });
  }

  // Staging shows at once and git follows, one call after the other; its own
  // answer then replaces what is shown here.
  function move(cmd, paths, change, done) {
    if (scm.busy) return;
    scm.acts += 1;
    const mine = scm.acts;
    const { root } = scm.repo;
    const set = new Set(paths);
    scm.repo.changes = scm.repo.changes.map((c) => (set.has(c.path) ? { ...c, ...change(c) } : c)).filter((c) => c.staged || c.unstaged);
    render();
    scm.queue = scm.queue.then(async () => {
      try {
        await invoke(cmd, { root, paths });
        if (done) done();
      } catch (e) {
        showStatus(errText(e), true);
        addLocalLog('Source control', cmd.replace('scm_', ''), `error: ${errText(e)}`);
      }
      if (mine === scm.acts) await refreshScm({ quiet: true });
    });
  }
  const stage = (paths) => move('scm_stage', paths, (c) => ({ staged: c.unstaged === '?' || c.staged === 'A' ? 'A' : c.unstaged || c.staged, unstaged: null }));
  const unstage = (paths) => move('scm_unstage', paths, (c) => ({ staged: null, unstaged: c.staged === 'A' ? '?' : c.unstaged || c.staged }));
  const discard = (paths) => move('scm_discard', paths, () => ({ unstaged: null }), () => {
    addLocalLog('Source control', `discarded changes to ${paths.join(', ')}`, 'ok');
  });

  function commit() {
    const text = message.value.trim();
    if (!text) message.focus();
    if (!scm.repo || !text) return;
    act('scm_commit', { message: text, all: !scm.repo.changes.some((c) => c.staged) }, (hash) => {
      message.value = '';
      showStatus(`Committed ${hash}.`);
      addLocalLog('Source control', `commit ${hash}: ${text.split('\n')[0]}`, 'ok');
    });
  }

  async function initRepo() {
    if (!scm.folder) return;
    scm.busy = true;
    render();
    try {
      await invoke('scm_init', { path: scm.folder });
      addLocalLog('Source control', `started a repository in ${scm.folder}`, 'ok');
    } catch (e) {
      showStatus(errText(e), true);
    }
    scm.busy = false;
    refreshScm();
  }

  /*── Side panel view ──*/
  // One box for all redraws: the cursor stays where the user types.
  const message = el('textarea', {
    'data-key': 'message', rows: '2', placeholder: 'Commit message (Ctrl+Enter to commit)', spellcheck: 'true',
    'aria-label': 'Commit message',
    onkeydown: (e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) { e.preventDefault(); commit(); } },
    oninput: () => updateCommitButton(),
  });
  const commitButton = el('button', { type: 'button', class: 'button primary', 'data-key': 'commit', onclick: commit }, 'Commit');
  const commitHint = el('p', { class: 'hint' });
  const commitBox = el('div', { class: 'scm-commit' }, message, commitButton, commitHint);

  function iconButton(label, path, key, onclick) {
    return el('button', { type: 'button', class: 'icon-button scm-act', 'data-key': key, 'aria-label': label, title: label, onclick }, svgIcon(path));
  }
  const ICON_PLUS = 'M12 5v14M5 12h14';
  const ICON_MINUS = 'M5 12h14';
  const ICON_UNDO = 'M9 14L4 9l5-5 M4 9h10a6 6 0 0 1 0 12h-3';

  function changeRow(change, staged) {
    const letter = staged ? change.staged : change.unstaged;
    const kind = fileKind(change.path);
    const isOpen = scm.open && scm.open.path === change.path && scm.open.staged === staged;
    const actions = [];
    if (staged) {
      actions.push(iconButton(`Unstage ${change.path}`, ICON_MINUS, `move ${change.path}`, () => unstage([change.path])));
    } else {
      if (letter !== '?') {
        actions.push(iconButton(`Discard changes to ${change.path}`, ICON_UNDO, `discard ${change.path}`, () => {
          scm.confirmDiscard = change.path;
          render();
        }));
      }
      actions.push(iconButton(`Stage ${change.path}`, ICON_PLUS, `move ${change.path}`, () => stage([change.path])));
    }
    const row = el('li', { class: 'scm-row' + (isOpen ? ' is-open' : '') },
      el('button', {
        type: 'button', class: 'scm-file', 'data-key': `file ${staged} ${change.path}`, 'aria-current': isOpen ? 'true' : null,
        title: `${change.path}${change.orig_path ? ` (was ${change.orig_path})` : ''}\n${STATUS_NAME[letter] || letter}${kind ? `, ${kind}` : ''}`,
        onclick: () => showDiff(change.path, staged),
      },
      el('span', { class: 'scm-name' }, baseName(change.path)),
      el('span', { class: 'scm-dir' }, dirName(change.path)),
      kind ? el('span', { class: 'scm-kind' }, kind) : null),
      el('span', { class: 'scm-actions' }, actions),
      el('span', { class: `scm-letter is-${letter === '?' ? 'untracked' : letter}`, title: STATUS_NAME[letter] || letter }, letterShown(letter)));
    if (!staged && scm.confirmDiscard === change.path) {
      return [row, el('li', { class: 'scm-confirm', role: 'alert' },
        el('span', {}, `Discard your changes to ${baseName(change.path)}? This can't be undone.`),
        el('span', { class: 'scm-confirm-actions' },
          el('button', { type: 'button', class: 'button danger', onclick: () => { scm.confirmDiscard = null; discard([change.path]); } }, 'Discard'),
          el('button', { type: 'button', class: 'button', onclick: () => { scm.confirmDiscard = null; render(); } }, 'Cancel')))];
    }
    return row;
  }

  const MOST_ROWS = 300;   // tens of thousands at once freeze the window
  function group(title, changes, staged) {
    if (!changes.length) return null;
    const all = changes.map((c) => c.path);
    const head = el('div', { class: 'scm-group-head' },
      el('h3', { class: 'subhead' }, title),
      el('span', { class: 'scm-group-actions' },
        staged
          ? iconButton('Unstage all', ICON_MINUS, 'unstage all', () => unstage(all))
          : iconButton('Stage all', ICON_PLUS, 'stage all', () => stage(all))),
      el('span', { class: 'view-count' }, String(changes.length)));
    return el('section', { class: 'scm-group' }, head,
      el('ul', { class: 'scm-list', 'aria-label': title }, changes.slice(0, MOST_ROWS).flatMap((c) => changeRow(c, staged))),
      changes.length > MOST_ROWS ? el('p', { class: 'hint scm-pad' }, `And ${(changes.length - MOST_ROWS).toLocaleString()} more. The buttons above work on all of them.`) : null);
  }

  function render() {
    const body = $('scmBody');
    const badge = $('scmBadge');
    const repo = scm.repo;
    const count = repo ? repo.changes.length : 0;
    badge.hidden = count === 0;
    badge.textContent = count > 99 ? '99+' : String(count);
    $('scmRefresh').disabled = scm.loading || !scm.folder;
    $('scmBranch').textContent = repo ? branchText(repo) : '';

    if (!scm.folder) {
      body.replaceChildren(empty('No folder open', 'Open a project folder in Explorer, then come back here to see its changes.',
        el('button', { type: 'button', class: 'button', onclick: () => setSideView('explorer') }, 'Open Explorer')));
      return;
    }
    if (scm.loading && repo === undefined) { body.replaceChildren(el('p', { class: 'hint scm-pad' }, 'Reading the folder…')); return; }
    if (scm.error) {
      body.replaceChildren(empty("Couldn't read source control", scm.error,
        el('button', { type: 'button', class: 'button', onclick: () => refreshScm() }, 'Try again')));
      return;
    }
    if (repo === null) {
      body.replaceChildren(empty('Not under source control',
        `${scm.folder} has no git repository. Start one to keep versions of everything in it: models, drawings, pictures, documents and code, from any app.`,
        el('button', { type: 'button', class: 'button primary', disabled: scm.busy, onclick: initRepo }, 'Start a repository')));
      return;
    }
    if (!repo) return;

    const staged = repo.changes.filter((c) => c.staged);
    const working = repo.changes.filter((c) => c.unstaged);
    const parts = [commitBox];
    if (!repo.changes.length) {
      parts.push(el('p', { class: 'hint scm-pad' }, repo.no_commits
        ? 'No files yet. Add files to this folder and they appear here.'
        : 'No changes. Everything in this folder matches the last commit.'));
    }
    const backups = working.filter((c) => c.unstaged === '?' && BACKUP.test(c.path)).length;
    if (backups) {
      parts.push(el('div', { class: 'scm-backups' },
        el('p', { class: 'hint' }, backups === 1 ? '1 of these files is a backup an app made.' : `${backups} of these files are backups that apps made.`),
        el('button', { type: 'button', class: 'button', 'data-key': 'backups', disabled: scm.busy, title: 'They stay in the folder, but no longer show here. The list is in the file .gitignore', onclick: () => act('scm_skip_backups', {}) }, 'Leave out backups')));
    }
    parts.push(group('Staged', staged, true), group('Changes', working, false));
    parts.push(historyBlock());
    updateCommitButton();
    redraw(body, parts.filter(Boolean));
  }

  function updateCommitButton() {
    if (!scm.repo) return;
    const any = scm.repo.changes.length;
    const staged = scm.repo.changes.filter((c) => c.staged).length;
    const text = message.value.trim();
    commitButton.textContent = staged || !any ? 'Commit' : 'Commit all';
    commitButton.disabled = scm.busy || !any || !text;
    commitHint.textContent = !any ? '' : !text ? 'Write what changed, then commit.'
      : staged ? `Commits the ${staged} staged file(s).`
      : `Nothing is staged, so all ${any} changed file(s) are committed.`;
  }

  function historyBlock() {
    if (!scm.log.length) return null;
    const d = el('details', { class: 'scm-history' },
      el('summary', {}, el('span', { class: 'subhead' }, 'Commits'), el('span', { class: 'view-count' }, String(scm.log.length))),
      el('ol', { class: 'scm-log' }, scm.log.map((c) => el('li', { title: `${c.hash} by ${c.author}, ${c.when}` },
        el('span', { class: 'scm-log-subject' }, c.subject),
        el('span', { class: 'scm-log-meta' }, `${c.when}, ${c.author}`)))));
    d.open = scm.historyOpen === true;
    d.addEventListener('toggle', () => { scm.historyOpen = d.open; });
    return d;
  }

  function branchText(repo) {
    if (!repo.branch) return 'Detached';
    const sync = [repo.ahead ? `${repo.ahead} to push` : '', repo.behind ? `${repo.behind} to pull` : ''].filter(Boolean).join(', ');
    return sync ? `${repo.branch} (${sync})` : repo.branch;
  }

  function empty(title, text, action) {
    return el('div', { class: 'empty' }, el('p', { class: 'empty-title' }, title), el('p', {}, text), action || null);
  }

  /*── Diff viewer (in the workspace) ──*/
  async function showDiff(path, staged, { keepScroll = false } = {}) {
    if (!scm.repo) return;
    const mine = scm.open = { path, staged };
    render();
    const view = $('diffView');
    $('diffActions').replaceChildren();
    const scroll = keepScroll ? $('diffBody').scrollTop : 0;
    view.hidden = false;
    $('diffTitle').textContent = baseName(path);
    $('diffPath').textContent = `${dirName(path) ? dirName(path) + '/' : ''}${staged ? ' (staged)' : ''}`.trim();
    const kind = fileKind(path);
    $('diffKind').textContent = kind || '';
    $('diffKind').hidden = !kind;
    if (!keepScroll) $('diffBody').replaceChildren(el('p', { class: 'hint diff-note' }, 'Loading…'));
    try {
      const { root } = scm.repo, ask = () => invoke('scm_compare', { root, path, staged });
      const [d, seen] = await Promise.all([invoke('scm_diff', { root, path, staged }), LOOKS.test(path) ? ask().catch(() => null) : null]);
      const c = seen || (d.binary ? await ask() : null);
      if (scm.open !== mine) return;   // closed, or another one was opened
      const last = scm.log[0];
      if (c && last && c.old_size != null && c.new_size != null && !scm.repo.changes.some((x) => x.path === path && x.staged && x.unstaged)) {
        $('diffActions').replaceChildren(el('button', { type: 'button', class: 'button', title: 'Saves the version of the last commit as a file of its own beside yours and opens that', onclick: () => S.openOlder(root, `${root}/${path}`, `git:${last.hash}`) }, 'Open the older version'));
      }
      $('diffBody').replaceChildren(...(c ? [comparison(c)] : []), ...(d.binary ? [] : [c ? el('details', { class: 'diff-lines' }, el('summary', {}, 'The file line by line'), renderDiff(d)) : renderDiff(d)]));
      $('diffBody').scrollTop = scroll;
    } catch (e) {
      if (scm.open === mine) $('diffBody').replaceChildren(el('p', { class: 'inline-error diff-note' }, errText(e)));
    }
  }

  /** Any two versions: `diff` in git's form, or a `note` when there is none. */
  S.showDiff = ({ title, path, diff, note, comparison: c, actions = [] }) => {
    scm.open = null;
    render();
    $('diffView').hidden = false;
    $('diffTitle').textContent = title;
    $('diffPath').textContent = path;
    $('diffKind').hidden = true;
    $('diffActions').replaceChildren(...actions);
    $('diffBody').replaceChildren(c ? comparison(c) : note || !diff ? el('p', { class: 'hint diff-note' }, note || 'This version is the same as the file now.') : renderDiff({ diff }));
    $('diffBody').scrollTop = 0;
  };

  function closeDiff() {
    scm.open = null;
    $('diffView').hidden = true;
    render();
  }

  // The words beside a part's name. A part that was added or removed has words
  // on one side only; a changed one shows both, or, when its words are the
  // same, says that something else about it changed.
  function partWords(p) {
    if (p.how !== 'changed') return p.now || p.was;
    if (p.was !== p.now) return `${p.was || 'as it was'} → ${p.now || 'shown'}`;
    return p.now ? `${p.now}, but something else about it changed` : '';
  }

  /** What changed inside an app's file: pictures, parts and sizes. */
  function comparison(c) {
    const kids = [];
    const picture = (src, label) => el('figure', {}, el('img', { src, alt: `${label}: preview kept in the file` }), el('figcaption', {}, label));
    if (c.old_picture || c.new_picture) {
      const both = c.old_picture && c.new_picture;
      kids.push(el('div', { class: 'cmp-pictures' },
        c.old_picture ? picture(c.old_picture, 'Before') : null,
        c.new_picture ? picture(c.new_picture, both ? 'Now' : c.old_size == null ? 'New file' : 'Picture in the file') : null));
    }
    const facts = c.facts.map(([k, a, b]) => [k, a, b, c.old_size != null && c.new_size != null && a !== b]);
    facts.push(['File size', c.old_size == null ? null : formatSize(c.old_size), c.new_size == null ? null : formatSize(c.new_size), c.old_size !== c.new_size && c.old_size != null && c.new_size != null]);
    kids.push(el('dl', { class: 'cmp-facts' }, facts.flatMap(([k, a, b, changed]) => [el('dt', {}, k),
      el('dd', { class: changed ? 'is-changed' : null }, changed ? `${a ?? 'none'} → ${b ?? 'none'}` : b ?? a)])));
    const fresh = c.old_size == null || c.new_size == null;
    const total = c.parts.length + c.same;
    if (c.parts.length) {
      const MANY = 300;
      kids.push(el('h3', { class: 'subhead' }, c.old_size == null ? 'In this new file' : c.new_size == null ? 'Was in this file' : 'What changed'),
        el('ul', { class: 'cmp-parts' }, c.parts.slice(0, MANY).map((p) => el('li', { class: `is-${p.how}` },
          el('span', { class: 'cmp-name' }, p.name),
          fresh ? null : el('span', { class: 'cmp-how' }, p.how),
          el('span', { class: 'cmp-words' }, partWords(p))))));
      if (c.parts.length > MANY) kids.push(el('p', { class: 'hint' }, `And ${c.parts.length - MANY} more.`));
    }
    if (c.same) kids.push(el('p', { class: 'hint' }, c.parts.length ? c.same === 1 ? '1 other part stayed the same.' : `${c.same} other parts stayed the same.` : `All ${total} parts are the same. What changed is something Taricha doesn't list, such as a setting, a colour or the view.`));
    if (!total && !c.facts.length && !c.old_picture && !c.new_picture) kids.push(el('p', { class: 'hint' }, fresh ? "Taricha can't look inside this kind of file, but it keeps every version you commit." : "Taricha can't look inside this kind of file. To compare, open the older version beside yours in its app."));
    return el('div', { class: 'diff-compare' }, kids);
  }
  function renderDiff(d) {
    const rows = [];
    let oldNo = 0, newNo = 0, added = 0, removed = 0, inHunk = false;
    const lines = d.diff.split('\n');
    const MAX_ROWS = 6000;
    for (const line of lines) {
      if (rows.length >= MAX_ROWS) break;
      // The lines before the first @@ are git's own. After it, "--- x" is a
      // removed line that began with "-- ".
      if (line.startsWith('@@')) inHunk = true; else if (line.startsWith('diff ')) inHunk = false;
      if (!inHunk) continue;
      const hunk = line.match(/^@@ -(\d+)(?:,\d+)? \+(\d+)(?:,\d+)? @@(.*)$/);
      if (hunk) {
        oldNo = Number(hunk[1]); newNo = Number(hunk[2]);
        rows.push(el('div', { class: 'diff-line is-hunk' }, el('span', { class: 'ln' }), el('span', { class: 'ln' }), el('code', {}, line)));
        continue;
      }
      if (line.startsWith('\\')) continue; // "\ No newline at end of file"
      const sign = line[0];
      if (sign === '+') {
        added++;
        rows.push(el('div', { class: 'diff-line is-add' }, el('span', { class: 'ln' }), el('span', { class: 'ln' }, String(newNo++)), el('code', {}, line.slice(1))));
      } else if (sign === '-') {
        removed++;
        rows.push(el('div', { class: 'diff-line is-del' }, el('span', { class: 'ln' }, String(oldNo++)), el('span', { class: 'ln' }), el('code', {}, line.slice(1))));
      } else if (sign === ' ') {
        rows.push(el('div', { class: 'diff-line' }, el('span', { class: 'ln' }, String(oldNo++)), el('span', { class: 'ln' }, String(newNo++)), el('code', {}, line.slice(1))));
      }
    }
    if (!rows.length) return el('p', { class: 'hint diff-note' }, 'No text changes (only file mode or line endings changed).');
    const frag = document.createDocumentFragment();
    frag.append(el('p', { class: 'diff-stats' },
      el('span', { class: 'is-add' }, `+${added}`), ' ', el('span', { class: 'is-del' }, `−${removed}`),
      d.truncated || rows.length >= MAX_ROWS ? ' (diff cut: the file changed a lot)' : ''));
    frag.append(el('div', { class: 'diff-table', role: 'table', 'aria-label': 'Changes' }, rows));
    return frag;
  }

  /*── Wiring ──*/
  $('scmRefresh').addEventListener('click', () => refreshScm());
  $('diffClose').addEventListener('click', closeDiff);
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !$('diffView').hidden && !document.querySelector('dialog[open]')) closeDiff();
  });
  document.addEventListener('studio:side', (e) => { if (e.detail === 'scm') refreshScm(); });
  document.addEventListener('studio:folder', () => { closeDiff(); if (state.layout.side === 'scm') refreshScm(); else { scm.repo = undefined; render(); } });
  // Coming back to the window: files may have changed in another program.
  window.addEventListener('focus', () => { if (state.layout.side === 'scm' && scm.folder) refreshScm({ quiet: true }); });

  render();
  if (state.layout.side === 'scm') refreshScm();
  else if (currentFolder()) refreshScm({ quiet: true }); // fills the change count badge
})();
