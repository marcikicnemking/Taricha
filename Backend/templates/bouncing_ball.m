% A ball that bounces, for GNU Octave or MATLAB.
% It writes bouncing_ball.csv: pick that file and click Show graph.

height = 2;       % metres
bounce = 0.8;     % how much speed is left after a bounce
g = 9.81;
dt = 0.005;

y = height;
v = 0;
rows = zeros(800, 2);
for i = 1:800
  v = v - g * dt;
  y = y + v * dt;
  if y < 0
    y = 0;
    v = -v * bounce;
  end
  rows(i, :) = [i * dt, y];
end

f = fopen('bouncing_ball.csv', 'w');
fprintf(f, 'time (s),height (m)\n');
fprintf(f, '%.3f,%.4f\n', rows');
fclose(f);
fprintf('Wrote bouncing_ball.csv\n');
