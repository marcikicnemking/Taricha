# Two steel bars that carry a load between them, for OpenSees.
# Millimetres, newtons and MPa.

wipe
model basic -ndm 2 -ndf 2

node 1 0 0
node 2 4000 0
node 3 2000 -1500
fix 1 1 1
fix 2 1 1

uniaxialMaterial Elastic 1 210000
element truss 1 1 3 500 1
element truss 2 2 3 500 1

timeSeries Linear 1
pattern Plain 1 1 {
    load 3 0 -20000
}

system BandSPD
numberer RCM
constraints Plain
integrator LoadControl 1.0
algorithm Linear
analysis Static
analyze 1

puts "The middle goes down by [format %.3f [expr -[nodeDisp 3 2]]] mm"
