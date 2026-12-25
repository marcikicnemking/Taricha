// The Formulas tab: a sheet of two lines, the materials, the skill packs and a table. A test can say:
//   M.bad       the second line has a mistake (so at the start)
//   M.ang       the second line is an angle
//   M.back      this text comes back from the app
//   M.gone      the app was closed
//   M.packFail  the skill pack isn't there any more
M.bad = true;

// What is asked goes here first, and to core.js when this has no answer (undefined). The files that build on
// this one put themselves in front in the same way: they keep the last `answerTo` and call it for the rest.
let answerTo = (c, a) => {
  const R = (line, name, value, unit, o = {}) => ({
    line,
    name,
    value,
    unit,
    si: value / 1000,
    input: true,
    angle: false,
    length: true,
    moves: false,
    error: null,
    ...o
  });
  if (c === 'formulas_uses')
    return [
      ['blender', true, false, 'formulas'],
      ['octave', false, 'octave', 'formulas'],
      ['freecad', true, false, 'formulas'],
      ['kicad', false, false, 'formulas'],
      ['solidworks', false, false, 'results']
    ].map(([id, live, test, file]) => ({ id, live, test, file }));
  if (c === 'materials')
    return MATS;
  if (c === 'packs')
    return PACKS;
  if (c === 'pack_lines') {
    if (M.packFail)
      throw "this skill pack isn't there any more";
    const p = PACKS.find(x => x.id === a.id);
    let fs = p.formulas.trim(), o = '';
    for (const f of p.fields) {
      const v = (a.values[f.name] || '').trim() || f.default || '';
      if (f.type === 'number') {
        const n = v.replace(',', '.');
        o += `${f.name} = ${(Number.isFinite(Number(n)) ? `${n} ${f.unit}` : v).trim()}\n`;
      }
      else if (f.type === 'material')
        fs = fs.replaceAll(`{${f.name}}`, v);
    }
    return o + fs + '\n';
  }
  if (c === 'formulas_load')
    return '';
  if (c === 'formulas_work')
    return M.bad
      ? [R(1, 'arm_length', 500, 'mm'), R(2, 'x', 0, '', { error: 'mass can\'t be added to length' })]
      : [R(1, 'arm_length', 500, 'mm'), R(2, 'reach', 250, 'mm', { angle: Boolean(M.ang) })];
  if (c === 'formulas_read') {
    if (M.gone)
      throw 'gone';
    return {
      t: 0,
      text: M.back || null,
      tested: [{ name: 'arm_length', there: .5, same: true }, { name: 'reach', there: .3, same: false }]
    };
  }
  if (c === 'formulas_test')
    return [{ name: 'arm_length', there: .5, same: true }, { name: 'reach', there: .3, same: false }];
  if (c === 'part_measure')
    return { name: 'Cube', text: 'part_volume = 8 mm^3\n', open: false };
  if (c === 'formulas_take')
    return 'reach = 2\n';
  if (c === 'table_read')
    return {
      columns: ['time (s)', 'bend'],
      rows: Array.from({ length: 61 }, (_, i) => [i / 30, Math.sin(i / 10) * 60]),
      all: 61
    };
  return undefined;
};
{
  const was = __TAURI__.core.invoke;
  __TAURI__.core.invoke = async (c, a) => {
    const r = answerTo(c, a);
    if (r !== undefined) {
      calls.push([c, a]);
      return r;
    }
    return was(c, a);
  };
}
