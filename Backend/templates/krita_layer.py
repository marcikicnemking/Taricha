# A new layer in Krita, filled with one colour.
#
# In Taricha, connect this file to Krita (Connections, New connection) and
# click Start. Change a number, save, and Krita follows.

from krita import Krita

RED, GREEN, BLUE = 46, 138, 238
WIDTH, HEIGHT = 200, 100

app = Krita.instance()
picture = app.activeDocument()
if picture is None:
    picture = app.createDocument(WIDTH, HEIGHT, "From Taricha", "RGBA", "U8", "", 300.0)
    app.activeWindow().addView(picture)

layer = picture.createNode("From Taricha", "paintlayer")
# Krita keeps a pixel as blue, green, red and how solid it is.
layer.setPixelData(bytes([BLUE, GREEN, RED, 255]) * (WIDTH * HEIGHT), 0, 0, WIDTH, HEIGHT)
picture.rootNode().addChildNode(layer, None)
picture.refreshProjection()
print("The layer is there")
