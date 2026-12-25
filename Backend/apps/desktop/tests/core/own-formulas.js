// Apps with formulas of their own, which go into the sheet and on along the line. A test can say:
//   M.own     the lines in each app
//   M.deaf    the app doesn't take the numbers that go back to it
//   M.script  the formulas in the script that goes along the line
//   M.wrote   the files that were written: [app, sheet]
{
  M.own = { blender: ['width = 2', 'half = width / 2'] };
  M.script = 'speed = 3\n';
  M.wrote = [];
  const was = answerTo;
  answerTo = (c, a) => {
    if (c === 'formulas_work')
      return a.sheet.split('\n').map((l, i) => [l.split('#')[0].trim(), i + 1]).filter(x => x[0]).map(([l, line]) => {
        const m = l.match(/^(\w+)\s*=\s*(.+)$/);
        const num = m && m[2].match(/^(-?[\d.]+)\s*(\w*)$/);
        return {
          line,
          name: m ? m[1] : '',
          value: num ? +num[1] : 1,
          unit: num ? num[2] : '',
          si: num ? +num[1] : 1,
          input: !!num,
          angle: false,
          length: false,
          moves: false,
          error: m ? null : 'write it as name = formula'
        };
      });
    if (c === 'formulas_own') {
      if (!M.own[a.tool_id]?.length)
        throw 'There are no formulas in it yet.';
      return { text: M.own[a.tool_id].join('\n') + '\n', plain: 0 };
    }
    if (c === 'formulas_give') {
      const s = a.sheet.split('\n');
      for (const n of a.names) {
        const i = M.own[a.tool_id].findIndex(l => l.startsWith(n + ' ='));
        if (!M.deaf)
          M.own[a.tool_id][i] = s.find(l => l.startsWith(n + ' ='));
      }
      return null;
    }
    if (c === 'formulas_take')
      return M.script;
    if (c === 'formulas_write') {
      M.wrote.push([a.tool_id, a.sheet]);
      return '/A/formulas-' + a.tool_id + '.py';
    }
    return was(c, a);
  };
}
