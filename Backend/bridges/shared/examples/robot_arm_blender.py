# Copyright (c) 2026 The Taricha authors. SPDX-License-Identifier: MIT
# A robot arm in Blender, driven by code.
#
# Save this file and the arm in Blender changes at once. While it runs you can
# also move the sliders in Taricha (Connections, at the bottom), or select a
# part in Blender and change it there. Sizes are in metres.

import math
import bpy

# Each control() is a slider in Taricha: name, start, lowest, highest.
UPPER = control("Upper arm (m)", 1.2, 0.5, 2.0)
FOREARM = control("Forearm (m)", 0.9, 0.3, 1.6)


def part(name, size, parent=None, at=(0, 0, 0)):
    """A box that stands on its joint, so turning it turns the arm there."""
    x, y, z = size[0] / 2, size[1] / 2, size[2]
    corners = [(-x, -y, 0), (x, -y, 0), (x, y, 0), (-x, y, 0), (-x, -y, z), (x, -y, z), (x, y, z), (-x, y, z)]
    sides = [(3, 2, 1, 0), (4, 5, 6, 7), (0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6), (3, 0, 4, 7)]
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(corners, [], sides)
    thing = bpy.data.objects.new(name, mesh)
    thing.location = at
    thing.parent = parent
    bpy.context.scene.collection.objects.link(thing)
    return thing


base = part("Base", (0.6, 0.6, 0.25))
shoulder = part("Upper arm", (0.18, 0.18, UPPER), base, (0, 0, 0.25))
elbow = part("Forearm", (0.14, 0.14, FOREARM), shoulder, (0, 0, UPPER))
hand = part("Hand", (0.3, 0.08, 0.12), elbow, (0, 0, FOREARM))


def update(t):
    """The control loop: called up to 60 times a second. t is in seconds."""
    speed = control("Speed", 1.0, 0.0, 4.0)
    reach = control("Reach (degrees)", 50, 0, 90)
    base.rotation_euler.z = t * speed * 0.5
    shoulder.rotation_euler.y = math.radians(reach) * (0.5 + 0.5 * math.sin(t * speed))
    elbow.rotation_euler.y = math.radians(reach) * (0.7 + 0.3 * math.cos(t * speed))
