// A small box with a lid, in millimetres.
// Export STL under the file list makes a file you can print.

width = 60;
depth = 40;
height = 25;
wall = 2;
gap = 0.2;      // room between the box and the lid

module box() {
    difference() {
        cube([width, depth, height]);
        translate([wall, wall, wall])
            cube([width - 2 * wall, depth - 2 * wall, height]);
    }
}

module lid() {
    cube([width, depth, wall]);
    translate([wall + gap, wall + gap, 0])
        cube([width - 2 * (wall + gap), depth - 2 * (wall + gap), 2 * wall]);
}

box();
translate([width + 10, 0, 0]) lid();
