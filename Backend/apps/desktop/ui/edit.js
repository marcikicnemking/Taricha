// Taricha — the Edit menu: undo and redo of what the user did
// in Taricha, and cut, copy, paste and select all, which work on text or on
// files, whichever the user was in last. Loaded before files.js.

(function () {
  const S = window.studio;

  /*── Undo and redo ──*/
  // Each step: { label, undo, redo }. A step that can't be undone any more goes.
  const done = [], undone = [];
  let busy = false;
  S.did = (label, undo, redo) => { done.push({ label, undo, redo }); if (done.length > 50) done.shift(); undone.length = 0; };
  async function step(from, to, way) {
    if (busy) return;
    const s = from.pop();
    if (!s) { S.showStatus(way === 'undo' ? 'Nothing to undo' : 'Nothing to redo'); return; }
    busy = true;
    try {
      await s[way]();
      to.push(s);
      S.showStatus(`${way === 'undo' ? 'Undone' : 'Done again'}: ${s.label}`);
    } catch (e) { reportError(`Couldn't ${way} "${s.label}"`, e); }
    busy = false;
  }

  // The place of the apps in the workspace: call after the user moved something.
  const places = () => JSON.stringify([freeBoxes(), prefs.plan ?? null]);
  let was = places();
  S.settled = () => { was = places(); };   // an app that is new got a place
  S.arranged = () => {
    const before = was, now = places();
    was = now;
    const [a, planA] = JSON.parse(before), [b, planB] = JSON.parse(now);
    const same = (x, y) => JSON.stringify(x) === JSON.stringify(y);
    // An app that is new here got its place by itself; which one lies on top isn't a step either.
    if (same(planA, planB) && !Object.keys(b).some((k) => a[k] && !same(a[k], b[k]))) return;
    const go = (to) => () => { was = to; const [f, p] = JSON.parse(to); placeApps(f, p); };
    S.did('moving an app', go(before), go(now));
  };

  /*── Text or files ──*/
  const isText = (n) => Boolean(n && n.isConnected && n.matches && (n.matches('textarea, input:not([type]), input[type=text], input[type=search], input[type=password], input[type=number]') || n.isContentEditable));
  // Where the user was before the menu took the keyboard.
  let last = null;
  document.addEventListener('pointerdown', (e) => { if (e.target.closest('#fileTree, #fileResults')) last = e.target; });
  document.addEventListener('focusin', (e) => { if (!e.target.closest('#menubar, .menu, .palette')) last = e.target; });
  const text = () => (isText(last) && last.getClientRects().length ? last : null)   // not one in a window that was closed;
  const inFiles = () => !text() && Boolean(state.explorer.marked.size);

  async function onText(node, what) {
    node.focus();
    if (what === 'paste') {
      const words = await navigator.clipboard.readText().catch(() => null);
      if (words == null) S.showStatus('Press Ctrl+V to paste here'); else document.execCommand('insertText', false, words);
    } else document.execCommand(what);
  }
  const run = (what) => {
    const node = text();
    if (node) return onText(node, what);
    if (what === 'undo') return step(done, undone, 'undo');
    if (what === 'redo') return step(undone, done, 'redo');
    return S.files[what]();
  };

  S.edit = {
    run, isText,
    menu() {
      const field = Boolean(text()), files = inFiles(), n = state.explorer.marked.size;
      const what = field ? '' : n > 1 ? ` ${n} files` : files ? ' file' : '';
      const say = (list) => (field || !list.length ? '' : `: ${list.at(-1).label}`);
      return [
        { label: `Undo${say(done)}`, id: 'undo', disabled: !field && !done.length, run: () => run('undo') },
        { label: `Redo${say(undone)}`, id: 'redo', disabled: !field && !undone.length, run: () => run('redo') },
        'sep',
        { label: `Cut${what}`, id: 'cut', disabled: !field && !files, run: () => run('cut') },
        { label: `Copy${what}`, id: 'copy', disabled: !field && !files, run: () => run('copy') },
        { label: 'Paste', id: 'paste', disabled: !field && !S.files.canPaste(), run: () => run('paste') },
        { label: 'Select all', id: 'select-all', disabled: !field && !state.explorer.root, run: () => run('selectAll') },
        'sep',
        { label: 'Edit the chosen file', id: 'edit-file', disabled: !state.explorer.selected, run: () => S.editor.open(state.explorer.selected.path) },
        { label: 'Save', id: 'save', disabled: !S.editor.active(), run: () => S.editor.save() },
        { label: 'Find', id: 'find', run: () => S.find() },
        { label: 'Replace', id: 'replace', disabled: !S.editor.active(), run: () => S.editor.find(true) },
        { label: 'Replace in all files…', id: 'replace-all', disabled: !state.explorer.root, run: () => S.editor.replaceAll() },
      ];
    },
  };
})();
