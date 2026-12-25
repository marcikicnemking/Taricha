// Taricha — AI sessions: the tabs above the chat, the list of
// every session, and saving them. The core keeps each session in its own file in
// the user's home folder (chat_list, chat_read, chat_save, chat_delete). The
// sessions themselves (`sessions`, `active`, makeSession) live in state.js.

(function () {
  const tabsBox = $('sessionTabs'), listBox = $('sessionList'), historyButton = $('aiHistory');
  let open = [active.id];        // ids of the tabs, left to right
  let asking = null;             // id whose delete button waits for the second click

  const isEmpty = (s) => s.loaded && !s.messages.length && !s.current;
  const status = (s) => s.current ? 'working' : s.unread ? 'unread' : 'idle';
  const STATUS_TEXT = { working: ', answering', unread: ', new answer', idle: '' };
  const dot = (s) => el('span', { class: `session-dot is-${status(s)}`, 'aria-hidden': 'true' });

  function remember() {
    const saved = (id) => sessions.has(id) && !isEmpty(sessions.get(id));
    savePrefs({ openSessions: open.filter(saved), activeSession: saved(active.id) ? active.id : null });
  }

  /*── Switching ──*/
  async function show(s, focus = 'input') {
    if (!$('customize').hidden) $('customDone').click();
    setList(false);
    if (s !== active) {
      active.scroll = els.aiMessages.scrollTop;
      active.draft = els.aiInput.value;
      active.box.hidden = true;
      if (isEmpty(active) && !active.draft.trim() && !active.attachments.length) drop(active);
      active = s;
      if (!s.box.isConnected) els.aiMessages.append(s.box);
      s.box.hidden = false;
      els.aiInput.value = s.draft;
      autosizeInput();
      renderAttachments();
    }
    s.unread = false;
    if (!open.includes(s.id)) open.push(s.id);
    if (!s.loaded) await read(s);
    if (s !== active) return;    // another tab was chosen while it loaded
    els.aiEmpty.hidden = !isEmpty(s);
    els.aiMessages.scrollTop = s.scroll === Infinity ? els.aiMessages.scrollHeight : s.scroll;
    renderSendButton();
    render();
    remember();
    if (focus === 'input') els.aiInput.focus();
    else if (focus === 'tab') tabsBox.querySelector('[aria-selected="true"]').focus();
  }

  // Read once, even when two clicks ask for it.
  function read(s) {
    s.reading = s.reading || invoke('chat_read', { id: s.id }).then((chat) => {
      s.messages = chat.messages;
      renderSaved(s);
      s.loaded = true;
    }).catch((e) => {
      // Not marked as loaded: sending here would overwrite the saved file.
      s.box.replaceChildren(el('p', { class: 'hint', role: 'alert' }, `This session couldn't be opened: ${errText(e)}`));
    }).finally(() => { s.reading = null; });
    return s.reading;
  }

  function drop(s) {
    s.box.remove();
    sessions.delete(s.id);
    open = open.filter((id) => id !== s.id);
  }

  function newSession() {
    window.studio.setPanel('ai', true);
    if (isEmpty(active)) { show(active); return; }
    const s = makeSession();
    sessions.set(s.id, s);
    show(s);
  }

  // Closing a tab keeps the session in the list, and lets its answer finish.
  function closeTab(s) {
    const at = open.indexOf(s.id);
    open = open.filter((id) => id !== s.id);
    if (s === active) {
      const next = sessions.get(open[Math.min(at, open.length - 1)]);
      if (next) show(next, 'tab');
      else if (isEmpty(s)) show(s);
      else newSession();
    } else {
      if (isEmpty(s)) drop(s);
      render();
      remember();
    }
  }

  async function remove(s) {
    if (asking !== s.id) { asking = s.id; renderList(); listBox.querySelector('.is-sure').focus(); return; }
    asking = null;
    s.deleted = true;
    if (s.current) stopStream(s);
    try {
      await s.saving;
      await invoke('chat_delete', { id: s.id });
    } catch (e) {
      s.deleted = false;
      reportError(`Delete ${s.title}`, e);
      return;
    }
    const wasActive = s === active;
    drop(s);
    if (wasActive) {
      const next = sessions.get(open[0]) || makeSession();
      sessions.set(next.id, next);
      await show(next, 'none');
      setList(true);
    }
    render();
    remember();
  }

  /*── Saving: one write at a time per session, the newest last ──*/
  function save(s) {
    if (s.deleted || !s.messages.length) return;
    s.updated = Date.now();
    const chat = structuredClone({ id: s.id, title: s.title, updated: s.updated, messages: s.messages });
    s.saving = Promise.resolve(s.saving)
      .then(() => s.deleted ? null : invoke('chat_save', { chat }))
      .catch((e) => reportError(`Save the session ${s.title}`, e));
    remember();
  }

  async function restore() {
    let saved = [];
    try { saved = await invoke('chat_list'); } catch (e) { reportError('Open saved sessions', e); }
    for (const info of saved) if (!sessions.has(info.id)) sessions.set(info.id, makeSession(info));
    const wanted = (Array.isArray(prefs.openSessions) ? prefs.openSessions : []).filter((id) => sessions.has(id));
    const front = sessions.get(prefs.activeSession);
    open = [...wanted, ...open.filter((id) => !wanted.includes(id))];
    // Leave the user where they are if they already started typing.
    if (front && isEmpty(active) && !els.aiInput.value.trim() && !active.attachments.length) await show(front, 'none');
    else render();
  }

  /*── Drawing ──*/
  function render() {
    renderTabs();
    if (!listBox.hidden) renderList();
  }

  function renderTabs() {
    const focused = tabsBox.contains(document.activeElement) && document.activeElement.getAttribute('role') === 'tab';
    tabsBox.replaceChildren(...open.map((id) => sessions.get(id)).map((s) => el('div', {
      class: `session-tab${s === active ? ' is-active' : ''}`, role: 'presentation',
      onauxclick: (e) => { if (e.button === 1) closeTab(s); },
    },
      el('button', {
        type: 'button', role: 'tab', 'aria-selected': String(s === active), 'aria-controls': 'aiMessages', tabindex: s === active ? '0' : '-1',
        'aria-label': s.title + STATUS_TEXT[status(s)], title: s.title, 'data-id': s.id, onclick: () => show(s),
      }, dot(s), el('span', { class: 'session-name' }, s.title)),
      el('button', { type: 'button', class: 'session-close', tabindex: '-1', 'aria-label': `Close ${s.title}`, title: 'Close tab (the session is kept)', onclick: () => closeTab(s) }, '×'))));
    const front = tabsBox.querySelector('[aria-selected="true"]');
    if (front) {
      front.parentElement.scrollIntoView({ block: 'nearest', inline: 'nearest' });
      if (focused) front.focus();
    }
  }

  function when(ms) {
    const min = Math.floor((Date.now() - ms) / 60000);
    if (min < 1) return 'now';
    if (min < 60) return `${min} min ago`;
    if (min < 24 * 60) return `${Math.floor(min / 60)} h ago`;
    return new Date(ms).toLocaleDateString(undefined, { day: 'numeric', month: 'short', year: min < 300 * 1440 ? undefined : 'numeric' });
  }

  function renderList() {
    const all = [...sessions.values()].filter((s) => !isEmpty(s)).sort((a, b) => b.updated - a.updated);
    listBox.replaceChildren(...all.map((s) => {
      const sure = asking === s.id;
      return el('div', { class: `session-row${s === active ? ' is-active' : ''}` },
        el('button', { type: 'button', class: 'session-open', title: s.title, 'aria-label': `Open ${s.title}${STATUS_TEXT[status(s)]}`, onclick: () => show(s) },
          dot(s), el('span', { class: 'session-name' }, s.title), el('span', { class: 'session-when' }, s.current ? 'answering' : when(s.updated))),
        el('button', {
          type: 'button', class: `session-delete${sure ? ' is-sure' : ''}`, title: 'Delete this session for good',
          'aria-label': sure ? `Delete ${s.title} for good` : `Delete ${s.title}`, onclick: () => remove(s),
        }, sure ? 'Delete?' : '×'));
    }));
    if (!all.length) listBox.append(el('p', { class: 'hint' }, 'No sessions yet. Your first message starts one.'));
  }

  function setList(show) {
    if (show && !$('customize').hidden) $('customDone').click();
    if (listBox.hidden === !show) return;
    asking = null;
    listBox.hidden = !show;
    els.aiMessages.hidden = show;
    historyButton.setAttribute('aria-expanded', String(show));
    if (show) renderList();
  }

  historyButton.addEventListener('click', () => {
    if (listBox.hidden) setList(true); else show(active, 'none');
  });
  listBox.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') { e.stopPropagation(); show(active, 'none'); historyButton.focus(); }
  });
  // Runs before custom.js opens its sheet over the same space.
  $('aiCustomize').addEventListener('click', () => setList(false));
  $('aiNew').addEventListener('click', newSession);
  tabsBox.addEventListener('keydown', (e) => {
    const id = e.target.dataset && e.target.dataset.id;
    if (!id) return;
    const at = open.indexOf(id), n = open.length;
    const to = { ArrowRight: (at + 1) % n, ArrowLeft: (at - 1 + n) % n, Home: 0, End: n - 1 }[e.key];
    if (to !== undefined) { e.preventDefault(); show(sessions.get(open[to]), 'tab'); }
    else if (e.key === 'Delete') { e.preventDefault(); closeTab(sessions.get(id)); }
  });

  window.renderSessions = render;
  window.saveSession = save;
  window.studio.newSession = newSession;
  render();
  restore();
})();
