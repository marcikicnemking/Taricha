# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: MIT
# A robot arm in FreeCAD, driven by code.
#
# Save this file and the arm in FreeCAD changes at once. While it runs you can
# also move the sliders in Taricha (Connections, at the bottom). Sizes are in
# millimetres.

import math
import FreeCAD
from FreeCAD import Placement, Rotation, Vector

# Each control() is a slider in Taricha: name, start, lowest, highest.
UPPER = control("Upper arm (mm)", 240, 100, 400)
FOREARM = control("Forearm (mm)", 180, 60, 320)

doc = FreeCAD.ActiveDocument or FreeCAD.newDocument("Robot")


def part(name, length, width, height):
    box = doc.addObject("Part::Box", name)
    box.Length, box.Width, box.Height = length, width, height
    return box


base = part("Base", 120, 120, 50)
shoulder = part("UpperArm", 36, 36, UPPER)
elbow = part("Forearm", 28, 28, FOREARM)
hand = part("Hand", 60, 16, 24)


def middle(box):
    """Boxes start at a corner: this moves them onto their joint."""
    return Placement(Vector(-box.Length.Value / 2, -box.Width.Value / 2, 0), Rotation())


def update(t):
    """The control loop: called up to 60 times a second. t is in seconds."""
    speed = control("Speed", 1.0, 0.0, 4.0)
    reach = control("Reach (degrees)", 50, 0, 90)
    turn = Placement(Vector(0, 0, 0), Rotation(Vector(0, 0, 1), math.degrees(t * speed * 0.5)))
    joint1 = turn * Placement(Vector(0, 0, 50), Rotation(Vector(0, 1, 0), reach * (0.5 + 0.5 * math.sin(t * speed))))
    joint2 = joint1 * Placement(Vector(0, 0, UPPER), Rotation(Vector(0, 1, 0), reach * (0.7 + 0.3 * math.cos(t * speed))))
    wrist = joint2 * Placement(Vector(0, 0, FOREARM), Rotation())
    base.Placement = turn * middle(base)
    shoulder.Placement = joint1 * middle(shoulder)
    elbow.Placement = joint2 * middle(elbow)
    hand.Placement = wrist * middle(hand)
