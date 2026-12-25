// Taricha: the folder in the Explorer. What changes files is in files.js.
// Uses state.js.

/*──────────────────────────────────────────────
  Explorer (read-only folder listing)
──────────────────────────────────────────────*/
function parentOf(path) {
  const trimmed = path.replace(/[\\/]+$/, '');
  const i = Math.max(trimmed.lastIndexOf('/'), trimmed.lastIndexOf('\\'));
  if (i < 0) return null;
  if (i === 0) return trimmed[0];                          // "/home" -> "/"
  const parent = trimmed.slice(0, i);
  return /^[A-Za-z]:$/.test(parent) ? parent + '\\' : parent; // "C:\Users" -> "C:\"
}

async function loadListing(path) {
  // What is shown stays until the new list is there.
  if (!state.explorer.listings.get(path)?.entries) { state.explorer.listings.set(path, 'loading'); renderExplorer(); }
  try {
    const entries = await invoke('list_dir', { path });
    state.explorer.listings.set(path, { entries: Array.isArray(entries) ? entries : [] });
  } catch (e) {
    state.explorer.listings.set(path, { error: errText(e) });
  }
  renderExplorer();
}

async function openFolder(path) {
  let p = (path || '').trim();
  if (!p) { showStatus('Type a folder path first.', true); els.folderPath.focus(); return; }
  const ex = state.explorer;
  const typed = ex.root = p;
  ex.listings.clear();
  ex.expanded.clear();
  ex.selected = null;
  els.folderPath.value = p;
  p = await invoke('path_here', { path: p }).catch(() => null) || p;   // a Windows path under WSL
  if (ex.root !== typed) return;
  ex.root = els.folderPath.value = p;
  await loadListing(p);
  if (ex.root !== p) return;   // another folder was opened meanwhile
  const top = ex.listings.get(p);
  const recent = (Array.isArray(prefs.recent) ? prefs.recent : []).filter((x) => x !== p);
  if (top && top.error) { savePrefs({ recent }); document.dispatchEvent(new CustomEvent('studio:file', { detail: null })); return; }
  savePrefs({ folder: p, recent: [p, ...recent].slice(0, 8) });
  addLocalLog('Explorer', `opened ${p}`, 'ok');
  document.dispatchEvent(new CustomEvent('studio:folder', { detail: p }));
}

async function startExplorer() {
  const ex = state.explorer, start = prefs.folder;
  const home = await invoke('home_dir', {}).catch(() => null);
  if (ex.root) return;   // the user was quicker
  if (start || home) await openFolder(start || home);
  else renderExplorer();
  // A drive that was taken out, or a folder that was deleted.
  if (start && home && ex.root === start && ex.listings.get(start)?.error) {
    await openFolder(home);
    showStatus(`${start} isn't there any more, so your home folder is open.`, true);
  }
}

function toggleFolder(path) {
  const ex = state.explorer;
  if (ex.expanded.has(path)) { ex.expanded.delete(path); renderExplorer(); return; }
  ex.expanded.add(path);
  if (!ex.listings.has(path)) loadListing(path); else renderExplorer();
}

// Files the user picked to do something with together, and the ones that are cut.
function rowClass(entry) {
  const { marked, cut } = state.explorer;
  return `tree-row${marked.has(entry.path) ? ' is-marked' : ''}${cut && cut.has(entry.path) ? ' is-cut' : ''}`;
}

function treeItems(path, depth) {
  const listing = state.explorer.listings.get(path);
  const note = (text) => el('li', { class: 'tree-note', style: `--depth:${depth}` }, text);
  if (!listing || listing === 'loading') return [note('Loading…')];
  if (listing.error) return depth === 0 ? [] : [note(`${listing.error}.`)];
  if (!listing.entries.length) return [note('Empty folder')];

  const items = listing.entries.map((entry) => {
    if (entry.is_dir) {
      const open = state.explorer.expanded.has(entry.path);
      return el('li', {},
        el('button', {
          type: 'button', class: rowClass(entry), style: `--depth:${depth}`, 'aria-expanded': String(open),
          'data-key': entry.path, title: entry.path, onclick: (e) => { if (!window.studio.files?.mark(e, entry)) toggleFolder(entry.path); },
          ondblclick: () => openFolder(entry.path),
        }, el('span', { class: 'tree-twisty', 'aria-hidden': 'true' }, '▶'), svgIcon(ICON_FOLDER, 'tree-icon'),
          el('span', { class: 'tree-name' }, entry.name)),
        open ? el('ul', { role: 'group' }, treeItems(entry.path, depth + 1)) : null);
    }
    const selected = state.explorer.selected && state.explorer.selected.path === entry.path;
    return el('li', {},
      el('button', {
        type: 'button', class: rowClass(entry), style: `--depth:${depth}`, 'aria-current': selected ? 'true' : null,
        'data-key': entry.path, title: entry.path, ondblclick: () => window.studio.files.edit(entry),
        onclick: (e) => {
          if (window.studio.files?.mark(e, entry)) return;
          state.explorer.selected = entry;
          showStatus(`${entry.name}, ${formatSize(entry.size)}`);
          els.fileTree.querySelector('[aria-current]')?.removeAttribute('aria-current');
          e.currentTarget.setAttribute('aria-current', 'true');
          document.dispatchEvent(new CustomEvent('studio:file', { detail: entry }));
        },
      }, el('span', { class: 'tree-twisty', 'aria-hidden': 'true' }), svgIcon(ICON_FILE, 'tree-icon'),
        el('span', { class: 'tree-name' }, entry.name),
        el('span', { class: 'tree-size' }, formatSize(entry.size))));
  });
  // MAX_ENTRIES in the core.
  return items.length < 2000 ? items : [...items, note('Only 2000 are shown. Search finds the others.')];
}

/** Read again what is shown, and leave everything else as it is. */
function refreshFolder() {
  const ex = state.explorer;
  if (!ex.root) return;
  if (!ex.listings.get(ex.root)?.entries) { openFolder(ex.root); return; }
  for (const path of ex.listings.keys()) {
    if (path === ex.root || ex.expanded.has(path)) loadListing(path); else ex.listings.delete(path);
  }
}

function renderExplorer() {
  const ex = state.explorer;
  const top = ex.root ? ex.listings.get(ex.root) : null;
  const error = top && top !== 'loading' && top.error;
  $('filesName').textContent = ex.root ? baseOf(ex.root) || ex.root : 'Files';
  els.explorerError.hidden = !error;
  els.explorerError.textContent = error ? `${error}.` : '';
  els.explorerEmpty.hidden = Boolean(ex.root);
  els.explorerUp.disabled = !ex.root || !parentOf(ex.root);
  els.explorerRefresh.disabled = !ex.root;
  els.statusFolder.textContent = ex.root && !error ? ex.root : '';
  els.statusFolder.title = ex.root || '';
  redraw(els.fileTree, ex.root ? treeItems(ex.root, 0) : []);
}
