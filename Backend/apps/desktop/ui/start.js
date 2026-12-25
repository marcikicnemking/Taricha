// Taricha: what the panels' own controls do, and the start. Comes after the files
// above it in index.html, and before those that add to window.studio.

/*──────────────────────────────────────────────
  Panel controls owned here
──────────────────────────────────────────────*/
els.fieldSelect.addEventListener('change', () => setDiscipline(els.fieldSelect.value));
els.bridgeTabs.addEventListener('click', (e) => {
  const b = e.target.closest('button[data-tab]');
  if (!b) return;
  state.bridgeTab = b.dataset.tab;
  renderTools();
});
els.bridgeTabs.addEventListener('keydown', (e) => {
  if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
  e.preventDefault();
  state.bridgeTab = state.bridgeTab === 'found' ? 'missing' : 'found';
  renderTools();
  els.bridgeTabs.querySelector(`[data-tab="${state.bridgeTab}"]`).focus();
});
els.bridgeScan.addEventListener('click', () => scanTools());
els.bridgeFilter.addEventListener('input', () => { state.bridgeFilter = els.bridgeFilter.value; renderTools(); });
els.folderForm.addEventListener('submit', (e) => { e.preventDefault(); openFolder(els.folderPath.value); });
els.explorerUp.addEventListener('click', () => { const p = parentOf(state.explorer.root || ''); if (p) openFolder(p); });
els.explorerRefresh.addEventListener('click', refreshFolder);
els.logClear.addEventListener('click', clearLog);

/*──────────────────────────────────────────────
  Init
──────────────────────────────────────────────*/
window.studio = {
  state, toggleConnection, openTool, setToolMode, refresh, setSideView, setPanel, togglePanel, setPanelTab,
  setPanelSize, resetPanelSize, SIZE_MIN, openFolder, clearLog, disconnectAll, showStatus,
};

renderLayout();
renderFields();
initSettings();
renderProvider();
renderAll();
renderExplorer();
// Before the scan, which can take a while: the taskbar is there at once.
if (remembered().size && !prefs.loadLate) invoke('warm_screens').catch(() => {});
// The search for apps can wait until the Bridges are looked at.
refresh().then(() => reconnect()).then(() => { if (!prefs.loadLate || state.layout.side === 'bridges') scanTools(); });
document.addEventListener('studio:side', (e) => { if (e.detail === 'bridges' && !state.scanned) scanTools(); });
if (state.layout.side === 'explorer' || prefs.folder) startExplorer();   // the File menu works in it, also while the panel is closed
