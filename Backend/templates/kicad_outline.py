# A board outline in KiCad's board editor.
#
# In Taricha, connect this file to KiCad (Connections, New connection) and
# click Start. Move a slider or save the file and the outline follows.

import pcbnew

WIDTH = control("Width (mm)", 60, 10, 200)
HEIGHT = control("Height (mm)", 40, 10, 200)

board = pcbnew.GetBoard()


def point(x, y):
    return pcbnew.VECTOR2I(pcbnew.FromMM(x), pcbnew.FromMM(y))


corners = [(0, 0), (WIDTH, 0), (WIDTH, HEIGHT), (0, HEIGHT)]
for start, end in zip(corners, corners[1:] + corners[:1]):
    line = pcbnew.PCB_SHAPE(board)
    line.SetShape(pcbnew.SHAPE_T_SEGMENT)
    line.SetStart(point(*start))
    line.SetEnd(point(*end))
    line.SetLayer(pcbnew.Edge_Cuts)
    board.Add(line)
print("The outline is there")
