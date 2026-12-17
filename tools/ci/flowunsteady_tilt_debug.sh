#!/usr/bin/env bash
# Debug helper: builds the transition vehicle and steps the kinematics by hand, printing where the
# tilting systems and rotors are, without running the vortex solver.
set -euo pipefail
f="$1"
n=$(grep -n '^# ----------------- 4) MONITORS' "$f" | cut -d: -f1)
head -n $((n-1)) "$f" > "${f%.jl}_dbg.jl"
if [ "${VARIANT:-A}" = B ]; then sed -i '/vlm.addwing(system, "Tilt/d' "${f%.jl}_dbg.jl"; fi
cat >> "${f%.jl}_dbg.jl" <<'JL'
println("---- DEBUG")
println("system.O = ", system.O, "  wing.O = ", wing.O)
for (i, t) in enumerate(tilts)
    println("tilt$i O = ", t.O, "  rotor._wingsystem.O = ", rotors[i]._wingsystem.O)
end
dt = ttot/nsteps
for k in 1:nsteps
    tt = k/nsteps
    uns.set_V(vehicle, Vref*Vvehicle(tt)); uns.set_W(vehicle, zeros(3))
    uns.nextstep_kinematic(vehicle, ttot/nsteps)
    uns.tilt_systems(vehicle, Tuple(tilt_angle(tt) for _ in tilts))
    if k in (1, 8, 24, 48)
        println("step $k  V = ", Vref*Vvehicle(tt), " angle = ", tilt_angle(tt))
        println("  system.O = ", system.O, "  wing.O = ", wing.O)
        for (i, t) in enumerate(tilts)
            println("  tilt$i O = ", t.O, "  Oaxis*[1,0,0] = ", t.Oaxis*[1,0,0], "  rotor._wingsystem.O = ", rotors[i]._wingsystem.O)
        end
    end
end
JL
echo "${f%.jl}_dbg.jl"
