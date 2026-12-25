model Heating "Water that warms up to the heat of its heater"
  parameter Real heater = 80 "Heater, degrees Celsius";
  parameter Real tau(unit = "s") = 60 "How slowly it follows";
  Real water(start = 20, fixed = true) "Water, degrees Celsius";
equation
  der(water) = (heater - water) / tau;
end Heating;
