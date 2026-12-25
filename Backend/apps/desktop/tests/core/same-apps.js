// Three apps were connected and Inside when Taricha closed. `CASE` is how it starts now:
// on = open the apps from last time, off = start empty, old = the list of open apps was never saved.
const CASE = new URLSearchParams(location.search).get('case');
{
  const all = ['blender', 'freecad', 'kicad'];
  const prefs = JSON.parse(localStorage.getItem('studio.prefs'));
  Object.assign(prefs, { connected: all, inside: all });
  if (CASE !== 'old') prefs.open = ['blender', 'freecad'];
  if (CASE === 'off') prefs.sameApps = false;
  localStorage.setItem('studio.prefs', JSON.stringify(prefs));
}
M.wins = { blender: 'ok', freecad: 'closed', kicad: 'ok' };
