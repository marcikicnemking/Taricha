// A part from FreeCAD in Blender, with sizes to find. A test can say:
//   M.links   one from FreeCAD to Blender, one back
//   M.fits    the sizes that give the shape, or a text for what goes wrong
//   M.no      why FreeCAD refuses the size
{
  M.links = [M.L('freecad', 'blender'), M.L('blender', 'freecad')];
  M.fits = [];
  const was = answerTo;
  answerTo = (c, a) => {
    if (c === 'conn_size_find') {
      if (typeof M.fits === 'string')
        throw M.fits;
      return { part: 'Plate', fits: structuredClone(M.fits) };
    }
    if (c === 'conn_size_set') {
      if (M.no)
        throw M.no;
      return null;
    }
    return was(c, a);
  };
}
