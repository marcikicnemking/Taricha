// A cup of tea that cools down, for Scilab.
// It writes cooling.csv: pick that file and click Show graph.

start = 90;        // degrees Celsius
room = 20;
halving = 12;      // minutes until half of the difference is gone

t = (0:60)';
temperature = room + (start - room) * 0.5 .^ (t / halving);
csvWrite([["time (min)", "temperature (C)"]; string([t, temperature])], "cooling.csv");
mprintf("After an hour it is %.1f degrees\n", temperature($));
