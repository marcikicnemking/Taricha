// The core on Windows, where an app can be shown inside Taricha. `M.wins` says what the window of each app is
// doing ('ok', 'busy', 'closed'…), `M.win` what all others do; `M.placed` is where the page wanted them last.
Object.assign(H, {
  windows_supported: () => true,
  outside_windows: () => null,
  place_tools: (a) => {
    M.placed = a.places;
    return a.places.map((p) => M.wins?.[p.tool] || M.win || 'closed');
  },
  warm_screens: () => null,
  shot_tool: () => ({ state: 'same', image: null }),
  open_tool: () => ({ help: null }),
});
