# A swing that slowly stops, worked out in Python.
#
# Run it with the button under the file list. It writes swing.csv beside itself:
# pick that file and click Show graph.

import csv
import math
from pathlib import Path

LENGTH = 1.5     # metres
START = 30       # degrees
DAMPING = 0.15   # how fast it slows down
GRAVITY = 9.81

speed = math.sqrt(GRAVITY / LENGTH)
rows = [(i / 50, START * math.exp(-DAMPING * i / 50) * math.cos(speed * i / 50)) for i in range(1001)]

target = Path(__file__).with_name("swing.csv")
with target.open("w", newline="") as f:
    out = csv.writer(f)
    out.writerow(["time (s)", "angle (degrees)"])
    out.writerows((f"{t:.2f}", f"{a:.4f}") for t, a in rows)
print(f"One swing takes {2 * math.pi / speed:.2f} s. Wrote {target.name}")
