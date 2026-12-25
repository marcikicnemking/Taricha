# A cube that turns in Blender.
#
# In Taricha, connect this file to Blender (Connections, New connection) and
# click Start. Then save it and Blender follows. Sizes are in metres.

import bpy

SIZE = control("Size (m)", 1.0, 0.2, 3.0)

s = SIZE / 2
corners = [(x, y, z) for x in (-s, s) for y in (-s, s) for z in (-s, s)]
sides = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
mesh = bpy.data.meshes.new("Cube from Taricha")
mesh.from_pydata(corners, [], sides)
cube = bpy.data.objects.new("Cube from Taricha", mesh)
bpy.context.scene.collection.objects.link(cube)


def update(t):
    """Called again and again. t is the time in seconds."""
    cube.rotation_euler.z = t * control("Speed", 1.0, 0.0, 5.0)
