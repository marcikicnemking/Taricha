# Places on a map in QGIS.
#
# In Taricha, connect this file to QGIS (Connections, New connection) and
# click Start. Add a place, save, and QGIS follows.

from qgis.core import QgsFeature, QgsGeometry, QgsPointXY, QgsProject, QgsVectorLayer

# Longitude first, then latitude.
PLACES = [(16.37, 48.21), (14.51, 46.05), (15.98, 45.81)]

layer = QgsVectorLayer("Point?crs=EPSG:4326", "Places from Taricha", "memory")
features = []
for lon, lat in PLACES:
    f = QgsFeature()
    f.setGeometry(QgsGeometry.fromPointXY(QgsPointXY(lon, lat)))
    features.append(f)
layer.dataProvider().addFeatures(features)
layer.updateExtents()
QgsProject.instance().addMapLayer(layer)
print(len(features), "places on the map")
