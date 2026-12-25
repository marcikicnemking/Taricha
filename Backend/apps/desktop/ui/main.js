// Taricha — menus and keyboard shortcuts.
// state.js owns state, rendering, Tauri events, AI chat and settings.
// main.js owns how the user drives the layout: the menu bar, shortcuts, the activity
// bar, panel toggles and drag handles.

(function () {
  const S = window.studio;

  /*──────────────── Commands (shared by menus and shortcuts) ────────────────*/
  function showExplorer() { S.setSideView('explorer'); }
  function showBridges() { S.setSideView('bridges'); }
  function showScm() { S.setSideView('scm'); }
  function findBridge() {
    S.setSideView('bridges');
    $('bridgeFilter').focus();
  }
  function exitApp() {
    const w = window.__TAURI__ && window.__TAURI__.window;
    if (w && w.getCurrentWindow) w.getCurrentWindow().close();
    else S.showStatus('Exit works in the Taricha app window.', true);
  }
  // In the open file, else in the bridges.
  S.find = () => { if (!S.editor.active() || !S.editor.find()) findBridge(); };
  function openDialog(id) { $(id).showModal(); }
  async function checkUpdates() {
    const says = $('updateSays'), get = $('updateGet');
    get.hidden = true;
    says.textContent = 'Asking GitHub…';
    if (!$('updateDialog').open) openDialog('updateDialog');
    try {
      const u = await invoke('update_check');
      get.hidden = !u.newer;
      says.textContent = u.newer ? `Version ${u.newest} is out. You have ${u.version}.`
        : u.newest ? `You have the newest version, ${u.version}.`
          : `You have version ${u.version}. No version has been published yet.`;
    } catch (e) { says.textContent = String(e?.message || e); }
  }
  $('updateGet').addEventListener('click', async () => {
    try { await invoke('update_page'); $('updateDialog').close(); } catch (e) { $('updateSays').textContent = String(e?.message || e); }
  });
  // The guide in Help: the topics stand in index.html, one shows at a time.
  const topics = [...$('helpNav').children];
  function showTopic(b) {
    for (const t of topics) {
      t.setAttribute('aria-current', String(t === b));
      $(`help-${t.dataset.topic}`).hidden = t !== b;
    }
    $('helpText').scrollTop = 0;
  }
  function openHelp(b = topics[0]) {
    showTopic(b);
    if (!document.querySelector('dialog[open]')) openDialog('helpDialog');
    b.focus();
  }
  for (const b of topics) b.addEventListener('click', () => showTopic(b));

  /*──────────────── Menu definitions ────────────────*/
  // Each item: { label, key, run, checked, radio } or 'sep' or { heading }.
  // Built on open, so check marks always match the current state.
  // `id` names a command of KEYS below, whose keys the user can change.
  const MENUS = [
    ['File', () => [
      ...S.files.menu(),
      { label: 'Exit', id: 'exit', run: exitApp },
    ]],
    ['Edit', () => [
      ...S.edit.menu(),
      'sep',
      { heading: 'When you resize an app' },
      { label: 'The other apps keep their size', radio: true, checked: isFree(), run: () => setSizing('free') },
      { label: 'The other apps grow or shrink', radio: true, checked: !isFree(), run: () => setSizing('shared') },
      'sep',
      { heading: 'When Taricha starts' },
      { label: 'Open the apps from last time', radio: true, checked: wantsSame(), run: () => setSameApps(true) },
      { label: 'Start with an empty workspace', radio: true, checked: !wantsSame(), run: () => setSameApps(false) },
      'sep',
      { heading: 'Make Taricha lighter' },
      { label: 'Lighter pictures of apps', checked: prefs.lightPictures === true, run: () => setLighter('lightPictures', !prefs.lightPictures) },
      { label: 'Load things when you open them', checked: prefs.loadLate === true, run: () => setLighter('loadLate', !prefs.loadLate) },
      'sep',
      { label: 'Settings…', id: 'settings', run: openSettings },
    ]],
    ['View', () => [
      { label: 'Search commands…', id: 'commands', run: openPalette },
      'sep',
      { label: 'Explorer', id: 'explorer', radio: true, checked: S.state.layout.side === 'explorer', run: showExplorer },
      { label: 'Bridges', id: 'bridges', radio: true, checked: S.state.layout.side === 'bridges', run: showBridges },
      { label: 'Source control', id: 'scm', radio: true, checked: S.state.layout.side === 'scm', run: showScm },
      { label: 'Side panel', id: 'sidebar', checked: Boolean(S.state.layout.side), run: toggleSidebar },
      'sep',
      { label: 'AI assistant', id: 'ai', checked: S.state.layout.ai, run: () => S.togglePanel('ai') },
      { label: 'Bottom panel', id: 'panel', checked: S.state.layout.log, run: () => S.togglePanel('log') },
      { label: 'Terminal', id: 'terminal', radio: true, checked: S.state.layout.log && S.state.layout.panelTab === 'terminal', run: () => S.setPanelTab('terminal') },
      { label: 'Output', radio: true, checked: S.state.layout.log && S.state.layout.panelTab === 'output', run: () => S.setPanelTab('output') },
      { label: 'Connections', radio: true, checked: S.state.layout.log && S.state.layout.panelTab === 'connections', run: () => S.setPanelTab('connections') },
      { label: 'Formulas', radio: true, checked: S.state.layout.log && S.state.layout.panelTab === 'formulas', run: () => S.setPanelTab('formulas') },
      { label: 'Activity log', radio: true, checked: S.state.layout.log && S.state.layout.panelTab === 'log', run: () => S.setPanelTab('log') },
      { label: 'New terminal', id: 'new-terminal', run: () => S.newTerminal && S.newTerminal() },
    ]],
    ['Bridges', () => [
      { label: 'Show bridges', id: 'bridges', run: showBridges },
      { label: 'Filter bridges', run: findBridge },
      { label: 'Disconnect all', run: S.disconnectAll },
    ]],
    ['Connections', () => {
      const all = S.connections.items();
      return [
        { label: 'New connection…', run: S.connections.open },
        { label: 'Show connections', run: () => S.setPanelTab('connections') },
        ...(all.length ? ['sep', { heading: 'Click to start or stop' }, ...all] : []),
        ...(S.connections.running() ? ['sep', { label: 'Stop all', run: S.connections.stopAll }] : []),
      ];
    }],
    ['Help', () => [
      { heading: 'How to use Taricha' },
      ...topics.map((b, i) => ({ label: b.textContent, id: i ? '' : 'help', run: () => openHelp(b) })),
      'sep',
      { label: 'Keyboard shortcuts', run: openShortcuts },
      { label: 'Check for updates', run: checkUpdates },
      { label: 'About Taricha', run: () => openDialog('aboutDialog') },
    ]],
  ];

  /*──────────────── Keys ────────────────*/
  // [keys, what it does, run, where it doesn't apply]. The user's own are in prefs.keys.
  const KEYS = {
    commands: ['Ctrl+Shift+P', 'Search commands', openPalette],
    settings: ['Ctrl+,', 'Settings', openSettings],
    'new-file': ['Ctrl+N', 'New file', S.files.newFile],
    'open-folder': ['Ctrl+O', 'Open a folder', S.files.openFolder],
    'search-files': ['Ctrl+Shift+F', 'Search in files', S.files.search],
    undo: ['Ctrl+Z', 'Undo', () => S.edit.run('undo'), 'files'],
    redo: ['Ctrl+Y', 'Redo', () => S.edit.run('redo'), 'files'],
    cut: ['Ctrl+X', 'Cut', () => S.edit.run('cut'), 'files'],
    copy: ['Ctrl+C', 'Copy', () => S.edit.run('copy'), 'files'],
    paste: ['Ctrl+V', 'Paste', () => S.edit.run('paste'), 'files'],
    'select-all': ['Ctrl+A', 'Select all', () => S.edit.run('selectAll'), 'files'],
    'edit-file': ['Ctrl+E', 'Edit the chosen file', () => { if (S.state.explorer.selected) S.editor.open(S.state.explorer.selected.path); }, 'editor'],
    save: ['Ctrl+S', 'Save the open file', () => S.editor.save(), 'editor'],
    find: ['Ctrl+F', 'Find in the open file, or filter bridges', () => S.find()],
    replace: ['Ctrl+H', 'Replace in the open file', () => S.editor.find(true), 'editor'],
    'replace-all': ['Ctrl+Shift+H', 'Replace in all files', () => S.editor.replaceAll()],
    explorer: ['Ctrl+Shift+E', 'Show the explorer', showExplorer],
    bridges: ['Ctrl+Shift+B', 'Show bridges', showBridges],
    scm: ['Ctrl+Shift+G', 'Show source control', showScm],
    sidebar: ['Ctrl+B', 'Show or hide the side panel', toggleSidebar],
    ai: ['Ctrl+Shift+A', 'Show or hide the AI assistant', () => S.togglePanel('ai')],
    panel: ['Ctrl+J', 'Show or hide the bottom panel', () => S.togglePanel('log')],
    terminal: ['Ctrl+`', 'Show the terminal', () => S.setPanelTab('terminal')],
    'new-terminal': ['Ctrl+Shift+`', 'New terminal', () => S.newTerminal && S.newTerminal()],
    help: ['F1', 'How to use Taricha', () => openHelp()],
    exit: ['Ctrl+Q', 'Close Taricha', exitApp],
  };
  const FIXED = ['cut', 'copy', 'paste', 'select-all'];   // the same in every text box
  const keyOf = (id) => (id && KEYS[id] ? (prefs.keys || {})[id] ?? KEYS[id][0] : '');
  /** The keys that are down, such as Ctrl+Shift+P. Empty while only Ctrl, Shift or Alt is. */
  function pressed(e) {
    const code = e.code || '';
    // Letters by their place when the keyboard writes another alphabet.
    const key = code === 'Backquote' ? '`' : /^[\x21-\x7e]$/.test(e.key) && !/^Digit/.test(code) ? e.key.toUpperCase() : /^(Key|Digit)/.test(code) ? code.slice(-1) : e.key;
    if (!key || ['Control', 'Shift', 'Alt', 'Meta', 'AltGraph', 'Dead', 'Unidentified'].includes(key)) return '';
    return `${e.ctrlKey || e.metaKey ? 'Ctrl+' : ''}${e.altKey ? 'Alt+' : ''}${e.shiftKey ? 'Shift+' : ''}${key === ' ' ? 'Space' : key}`;
  }
  function commandOf(e) {
    const keys = pressed(e);
    return keys && Object.keys(KEYS).find((id) => keyOf(id) === keys);
  }

  function openShortcuts() {
    drawShortcuts();
    if (!$('shortcutsDialog').open) openDialog('shortcutsDialog');
  }
  function drawShortcuts(says = '') {
    $('shortcutSays').textContent = says;
    redraw($('shortcutKeys'), Object.entries(KEYS).flatMap(([id, [, label]]) => [
      el('dt', {}, label),
      el('dd', {}, el('button', { type: 'button', class: 'key-button', 'data-key': id, disabled: FIXED.includes(id), 'aria-label': `${label}: ${keyOf(id) || 'no keys'}. Change`, onclick: (e) => catchKeys(id, e.currentTarget) }, keyOf(id) || 'None'))]));
    $('shortcutReset').disabled = !Object.keys(prefs.keys || {}).length;
  }
  // The next keys the user presses are the new ones. Escape leaves it, Backspace takes them away.
  function catchKeys(id, button) {
    button.textContent = 'Press the keys…';
    const stop = (says) => { button.removeEventListener('keydown', down, true); button.removeEventListener('blur', leave); drawShortcuts(says); $('shortcutKeys').querySelector(`[data-key="${id}"]`).focus(); };
    const leave = () => { button.removeEventListener('keydown', down, true); drawShortcuts(); };
    const down = (e) => {
      if (e.key === 'Tab') return;
      e.preventDefault();
      e.stopPropagation();
      const keys = e.key === 'Backspace' ? '' : pressed(e);
      if (e.key === 'Escape') { stop(''); return; }
      if (!keys && e.key !== 'Backspace') return;
      const other = keys && Object.keys(KEYS).find((x) => x !== id && keyOf(x) === keys);
      if (other) { stop(`${keys} is already used for: ${KEYS[other][1]}. Change that one first.`); return; }
      if (keys && !/^(Ctrl|Alt)\+|^F\d+$/.test(keys)) { stop(`${keys} alone would get in the way of typing. Use it with Ctrl or Alt.`); return; }
      const own = { ...(prefs.keys || {}), [id]: keys };
      if (keys === KEYS[id][0]) delete own[id];
      savePrefs({ keys: own });
      stop(keys ? `${KEYS[id][1]} is now ${keys}.` : `${KEYS[id][1]} has no keys now.`);
    };
    button.addEventListener('keydown', down, true);
    button.addEventListener('blur', leave);
    button.focus();
  }
  $('shortcutReset').addEventListener('click', () => { savePrefs({ keys: {} }); drawShortcuts('All shortcuts are as they were at first.'); });

  /*──────────────── Settings ────────────────*/
  const SIZES = [[0.92, 'Small'], [1, 'Normal'], [1.15, 'Large'], [1.3, 'Larger']];
  function applyTextSize() {
    const by = SIZES.some(([n]) => n === prefs.textSize) ? prefs.textSize : 1;
    for (const [name, px] of [['xs', 11], ['sm', 12], ['md', 13], ['lg', 15]]) document.documentElement.style.setProperty(`--text-${name}`, `${Math.round(px * by * 2) / 2}px`);
    document.dispatchEvent(new CustomEvent('studio:text-size'));
  }
  applyTextSize();
  // From the Edit menu or Settings. The second one is for the start of Taricha.
  function setLighter(name, on) {
    savePrefs({ [name]: on });
    if (name === 'loadLate') S.showStatus('This counts from the next time you open Taricha');
  }
  function setSameApps(on) {
    savePrefs({ sameApps: on });
    S.showStatus(on ? 'The apps you have inside now open again the next time Taricha starts' : 'Taricha starts with an empty workspace next time');
  }
  function openSettings() {
    const lighter = (label, name) => { const i = el('input', { type: 'checkbox', onchange: () => setLighter(name, i.checked) }); i.checked = prefs[name] === true; return el('label', { class: 'conn-check' }, i, label); };
    const radio = (label, on, run, name = 'setResize') => { const i = el('input', { type: 'radio', name, onchange: run }); i.checked = on; return el('label', { class: 'conn-check' }, i, label); };
    const size = el('select', { id: 'setText', onchange: () => { savePrefs({ textSize: Number(size.value) }); applyTextSize(); } }, SIZES.map(([n, label]) => el('option', { value: String(n) }, label)));
    size.value = String(SIZES.some(([n]) => n === prefs.textSize) ? prefs.textSize : 1);
    const apps = connectedTools().filter((t) => t.opens).map((t) => {
      const s = el('select', { id: `set-${t.id}`, onchange: () => S.setToolMode(t.id, s.value) }, el('option', { value: 'outside' }, 'In its own window'), el('option', { value: 'inside' }, 'Inside Taricha'));
      s.value = isInside(t) ? 'inside' : 'outside';
      return el('div', { class: 'set-row' }, el('label', { for: `set-${t.id}` }, t.name), s);
    });
    const part = (title, ...kids) => el('section', { class: 'set-part' }, el('h3', {}, title), ...kids);
    $('settingsBody').replaceChildren(
      part('AI model', el('div', { class: 'set-row' }, el('span', {}, prefs.model ? `${$('providerSummary').textContent}: ${prefs.model}` : 'No model chosen yet'),
        el('button', { type: 'button', class: 'button', onclick: () => { $('settingsDialog').close(); S.setPanel('ai', true); $('providerCard').open = true; $('providerCard').querySelector('summary').focus(); } }, 'Change…'))),
      part('Text', el('div', { class: 'set-row' }, el('label', { for: 'setText' }, 'Size of the text'), size)),
      part('When you resize an app', radio('The other apps keep their size', isFree(), () => setSizing('free')), radio('The other apps grow or shrink', !isFree(), () => setSizing('shared'))),
      part('When Taricha starts', radio('Open the apps from last time', wantsSame(), () => setSameApps(true), 'setStart'), radio('Start with an empty workspace', !wantsSame(), () => setSameApps(false), 'setStart')),
      part('Make Taricha lighter', lighter('Lighter pictures of apps', 'lightPictures'), lighter('Load things when you open them', 'loadLate')),
      part('Where your apps open', ...(apps.length ? apps : [el('p', { class: 'hint' }, 'Connect an app in the Bridges panel, and you can choose here whether it opens inside Taricha or in its own window.')])),
      part('Keys', el('div', { class: 'set-row' }, el('span', {}, 'Change the keyboard shortcuts'), el('button', { type: 'button', class: 'button', onclick: () => { $('settingsDialog').close(); openShortcuts(); } }, 'Open…'))));
    openDialog('settingsDialog');
  }

  /*──────────────── Search commands ────────────────*/
  // Everything in the menus, and each app: open, connect and disconnect.
  function commands() {
    const out = [];
    for (const [title, build] of MENUS) {
      let head = '';
      for (const i of build()) {
        if (i.heading) { head = i.heading; continue; }
        if (i === 'sep') { head = ''; continue; }
        if (i.disabled || i.id === 'commands') continue;
        const verb = title === 'Connections' && 'checked' in i ? (i.checked ? 'Stop ' : 'Start ') : '';
        out.push({ label: `${verb}${i.label}`, where: head && head !== 'How to use Taricha' ? `${title}, ${head}` : title, key: keyOf(i.id), run: i.run });
      }
    }
    for (const t of S.state.tools) {
      if (t.connected && t.opens && !isMissing(t)) out.push({ label: `Open ${t.name}`, where: 'Apps', run: () => { S.state.chips[t.id] = true; S.openTool(t); } });
      if (t.connected || !isMissing(t)) out.push({ label: `${t.connected ? 'Disconnect' : 'Connect'} ${t.name}`, where: 'Apps', run: () => S.toggleConnection(t) });
    }
    return out;
  }
  function openPalette() {
    const all = commands();
    let hits = [], at = 0;
    const input = el('input', { type: 'text', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'paletteList', 'aria-label': 'Search commands', placeholder: 'What do you want to do?', spellcheck: 'false', autocomplete: 'off' });
    const list = el('ul', { id: 'paletteList', role: 'listbox', 'aria-label': 'Commands' });
    const dialog = el('dialog', { class: 'dialog palette', 'aria-label': 'Search commands' }, input, list);
    const go = (c) => { dialog.close(); dialog.remove(); if (c) c.run(); };
    const aim = (i) => {
      at = Math.max(0, Math.min(i, hits.length - 1));
      [...list.children].forEach((n, k) => n.setAttribute('aria-selected', String(k === at)));
      input.setAttribute('aria-activedescendant', hits.length ? `cmd-${at}` : '');
      list.children[at]?.scrollIntoView?.({ block: 'nearest' });
    };
    const draw = () => {
      const words = input.value.toLowerCase().split(/\s+/).filter(Boolean);
      const rank = (c) => { const l = c.label.toLowerCase(); return l.startsWith(words[0]) ? 0 : l.includes(words[0]) ? 1 : 2; };
      hits = all.filter((c) => words.every((w) => `${c.label} ${c.where}`.toLowerCase().includes(w)));
      if (words.length) hits = hits.map((c, i) => [rank(c), i, c]).sort((a, b) => a[0] - b[0] || a[1] - b[1]).map((x) => x[2]);
      hits = hits.slice(0, 60);
      list.replaceChildren(...(hits.length ? hits.map((c, i) => el('li', { id: `cmd-${i}`, role: 'option', onclick: () => go(c), onpointermove: () => { if (at !== i) aim(i); } }, el('span', {}, c.label), el('span', { class: 'palette-where' }, c.where), el('kbd', {}, c.key || ''))) : [el('li', { class: 'hint' }, 'Nothing found. Try another word.')]));
      aim(0);
    };
    input.addEventListener('input', draw);
    input.addEventListener('keydown', (e) => {
      const to = { ArrowDown: at + 1, ArrowUp: at - 1, PageDown: at + 8, PageUp: at - 8 }[e.key];
      if (to !== undefined) { e.preventDefault(); aim(to); }
      if (e.key === 'Enter') { e.preventDefault(); if (hits[at]) go(hits[at]); }
    });
    dialog.addEventListener('pointerdown', (e) => { if (e.target === dialog) dialog.close(); });
    dialog.addEventListener('close', () => dialog.remove());
    document.body.append(dialog);
    draw();
    dialog.showModal();
    input.focus();
  }

  let lastSide = S.state.layout.side || 'bridges';
  function toggleSidebar() {
    if (S.state.layout.side) { lastSide = S.state.layout.side; S.setSideView(null); }
    else S.setSideView(lastSide);
  }

  /*──────────────── Menu bar ────────────────*/
  const roots = MENUS.map(([title, build], i) => {
    const id = `menu-${title.toLowerCase()}`;
    const button = el('button', {
      type: 'button', class: 'menu-button', id, role: 'menuitem', 'aria-haspopup': 'menu', 'aria-expanded': 'false', tabindex: i === 0 ? '0' : '-1',
    }, title);
    const menu = el('div', { class: 'menu', role: 'menu', 'aria-labelledby': id, hidden: true });
    $('menubar').append(el('div', { class: 'menu-root' }, button, menu));
    return { build, button, menu };
  });

  let openIndex = -1;

  function fillMenu(root) {
    root.menu.replaceChildren(...root.build().map((item) => {
      if (item === 'sep') return el('div', { class: 'menu-sep', role: 'separator' });
      if (item.heading) return el('div', { class: 'menu-label', role: 'presentation' }, item.heading);
      const hasCheck = 'checked' in item, key = keyOf(item.id);
      return el('button', {
        type: 'button', class: 'menu-item', tabindex: '-1', 'aria-keyshortcuts': key || null,
        role: hasCheck ? (item.radio ? 'menuitemradio' : 'menuitemcheckbox') : 'menuitem',
        'aria-checked': hasCheck ? String(item.checked) : null,
        disabled: item.disabled, onclick: () => { closeMenus(true); item.run(); },
      },
        el('span', { class: 'menu-check', 'aria-hidden': 'true' }, item.checked ? (item.radio ? '●' : '✓') : ''),
        el('span', {}, item.label),
        el('span', { class: 'menu-key' }, key || item.note || ''));
    }));
  }

  const menuItems = (root) => [...root.menu.querySelectorAll('.menu-item:not(:disabled)')];

  function openMenu(i, focus = 'first') {
    if (openIndex !== -1 && openIndex !== i) closeMenus(false);
    const root = roots[i];
    fillMenu(root);
    root.menu.hidden = false;
    root.button.setAttribute('aria-expanded', 'true');
    setRoving(i);
    openIndex = i;
    const items = menuItems(root);
    if (focus === 'first' && items[0]) items[0].focus();
    else if (focus === 'last' && items.length) items[items.length - 1].focus();
  }

  function closeMenus(returnFocus) {
    if (openIndex === -1) return;
    const root = roots[openIndex];
    root.menu.hidden = true;
    root.button.setAttribute('aria-expanded', 'false');
    if (returnFocus) root.button.focus();
    openIndex = -1;
  }

  function setRoving(i) {
    roots.forEach((r, j) => { r.button.tabIndex = j === i ? 0 : -1; });
  }

  roots.forEach((root, i) => {
    root.button.addEventListener('click', () => {
      if (openIndex === i) closeMenus(true); else openMenu(i, 'none');
    });
    // Moving across the bar while a menu is open switches menus, like a desktop app.
    root.button.addEventListener('mouseenter', () => {
      if (openIndex !== -1 && openIndex !== i) openMenu(i, 'none');
    });
    root.button.addEventListener('keydown', (e) => {
      const n = roots.length;
      if (e.key === 'ArrowRight' || e.key === 'ArrowLeft') {
        e.preventDefault();
        const next = (i + (e.key === 'ArrowRight' ? 1 : -1) + n) % n;
        if (openIndex !== -1) openMenu(next); else { setRoving(next); roots[next].button.focus(); }
      } else if (e.key === 'ArrowDown' || e.key === 'Enter' || e.key === ' ') {
        e.preventDefault();
        openMenu(i, 'first');
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        openMenu(i, 'last');
      } else if (e.key === 'Escape') {
        closeMenus(false);
        root.button.blur();
      }
    });
    root.menu.addEventListener('keydown', (e) => {
      const items = menuItems(root);
      const at = items.indexOf(document.activeElement);
      const move = (k) => { e.preventDefault(); items[(k + items.length) % items.length].focus(); };
      switch (e.key) {
        case 'ArrowDown': move(at + 1); break;
        case 'ArrowUp': move(at - 1); break;
        case 'Home': move(0); break;
        case 'End': move(items.length - 1); break;
        case 'ArrowRight': e.preventDefault(); openMenu((i + 1) % roots.length); break;
        case 'ArrowLeft': e.preventDefault(); openMenu((i - 1 + roots.length) % roots.length); break;
        case 'Escape': e.preventDefault(); closeMenus(true); break;
        case 'Tab': closeMenus(false); break;
        default:
          // Type-ahead: jump to the next item starting with the typed letter.
          if (e.key.length === 1 && /\S/.test(e.key)) {
            const ch = e.key.toLowerCase();
            const order = [...items.slice(at + 1), ...items.slice(0, at + 1)];
            const hit = order.find((b) => b.children[1].textContent.toLowerCase().startsWith(ch));   // [0] is the check mark
            if (hit) { e.preventDefault(); hit.focus(); }
          }
      }
    });
    root.menu.addEventListener('mouseover', (e) => {
      const item = e.target.closest('.menu-item');
      if (item) item.focus();
    });
  });

  document.addEventListener('pointerdown', (e) => {
    if (openIndex !== -1 && !e.target.closest('.menu-root')) closeMenus(false);
  });
  window.addEventListener('blur', () => closeMenus(false));

  /*──────────────── Keyboard shortcuts ────────────────*/
  let altAlone = false;
  document.addEventListener('keydown', (e) => {
    altAlone = e.key === 'Alt' && !e.ctrlKey && !e.shiftKey && !e.metaKey;
    const id = commandOf(e);
    if (!id) return;
    const text = S.edit.isText(e.target), shell = e.target.closest?.('.xterm');
    // Text boxes and the terminal have these themselves.
    if (KEYS[id][3] === 'files') {
      if (text || shell || (id === 'copy' && String(window.getSelection()))) return;
      const inList = !document.activeElement || document.activeElement === document.body || document.activeElement.closest('#viewExplorer');
      if (!['undo', 'redo'].includes(id) && (S.state.layout.side !== 'explorer' || !inList)) return;
    }
    if (KEYS[id][3] === 'editor' && shell) return;
    if (document.querySelector('dialog[open]')) { if (id !== 'select-all') e.preventDefault(); return; }
    e.preventDefault();
    closeMenus(false);
    KEYS[id][2]();
  });
  // Pressing and releasing Alt on its own moves focus to the menu bar.
  document.addEventListener('keyup', (e) => {
    if (e.key === 'Alt' && altAlone) {
      e.preventDefault();
      const target = roots.find((r) => r.button.tabIndex === 0) || roots[0];
      target.button.focus();
    }
    altAlone = false;
  });

  /*──────────────── Activity bar and panel toggles ────────────────*/
  for (const b of document.querySelectorAll('.activity[data-view]')) {
    b.addEventListener('click', () => S.setSideView(b.dataset.view, { toggle: true }));
  }
  $('sidebarToggle').addEventListener('click', toggleSidebar);
  $('aiToggle').addEventListener('click', () => S.togglePanel('ai'));
  $('aiClose').addEventListener('click', () => { S.setPanel('ai', false); $('aiToggle').focus(); });
  $('logClose').addEventListener('click', () => { S.setPanel('log', false); $('panelToggle').focus(); });
  $('panelToggle').addEventListener('click', () => S.togglePanel('log'));
  for (const t of document.querySelectorAll('.panel-tabs [role=tab]')) {
    t.addEventListener('click', () => S.setPanelTab(t.dataset.tab));
    t.addEventListener('keydown', (e) => {
      if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
      e.preventDefault();
      const tabs = [...document.querySelectorAll('.panel-tabs [role=tab]')].map((x) => x.dataset.tab);
      const next = tabs[(tabs.indexOf(t.dataset.tab) + (e.key === 'ArrowRight' ? 1 : -1) + tabs.length) % tabs.length];
      S.setPanelTab(next);
      document.querySelector(`.panel-tabs [data-tab="${next}"]`).focus();
    });
  }


  /*──────────────── Drag handles ────────────────*/
  // Drag to resize; drag far past the minimum to collapse (like Claude's sidebar).
  // Keyboard: arrows resize by 16px (Shift: 64px), Home/End jump to min/max,
  // Enter collapses, double-click resets to the default size.
  const COLLAPSE_SLACK = 72;
  const collapse = {
    sidebar: () => { lastSide = S.state.layout.side || lastSide; S.setSideView(null); $('sidebarToggle').focus(); },
    assistant: () => { S.setPanel('ai', false); $('aiToggle').focus(); },
    log: () => S.setPanel('log', false),
  };
  const sizeOf = (name) => S.state.layout.sizes[name];

  for (const handle of document.querySelectorAll('.resizer[data-panel]')) {
    const name = handle.dataset.panel;
    const horizontal = name === 'log';
    // Which way the panel grows: sidebar grows right, AI panel grows left, log grows up.
    const sign = name === 'sidebar' ? 1 : -1;

    handle.addEventListener('pointerdown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      handle.setPointerCapture(e.pointerId);
      handle.classList.add('is-active');
      const app = $('app');
      app.classList.add('is-resizing');
      if (horizontal) app.classList.add('is-resizing-h');
      const start = horizontal ? e.clientY : e.clientX;
      const startSize = sizeOf(name);
      let wantCollapse = false;

      const move = (ev) => {
        const pos = horizontal ? ev.clientY : ev.clientX;
        const want = startSize + sign * (pos - start);
        wantCollapse = want < S.SIZE_MIN[name] - COLLAPSE_SLACK;
        handle.classList.toggle('is-collapsing', wantCollapse);
        S.setPanelSize(name, want, false);
      };
      const end = () => {
        handle.removeEventListener('pointermove', move);
        handle.removeEventListener('pointerup', end);
        handle.removeEventListener('pointercancel', end);
        handle.classList.remove('is-active', 'is-collapsing');
        app.classList.remove('is-resizing', 'is-resizing-h');
        if (wantCollapse) { S.setPanelSize(name, startSize); collapse[name](); }
        else S.setPanelSize(name, sizeOf(name));
      };
      handle.addEventListener('pointermove', move);
      handle.addEventListener('pointerup', end);
      handle.addEventListener('pointercancel', end);
    });

    handle.addEventListener('dblclick', () => S.resetPanelSize(name));

    handle.addEventListener('keydown', (e) => {
      const grow = horizontal ? { ArrowUp: 1, ArrowDown: -1 } : { ArrowRight: sign, ArrowLeft: -sign };
      if (e.key in grow) {
        e.preventDefault();
        S.setPanelSize(name, sizeOf(name) + grow[e.key] * (e.shiftKey ? 64 : 16));
      } else if (e.key === 'Home') {
        e.preventDefault(); S.setPanelSize(name, 0);
      } else if (e.key === 'End') {
        e.preventDefault(); S.setPanelSize(name, 1e6);
      } else if (e.key === 'Enter') {
        e.preventDefault(); collapse[name]();
      }
    });
  }
})();
