# Installs FLOWUnsteady and its unregistered dependencies the way its documentation says
# (docs/src/installation/general.md, "Add FLOWUnsteady"). PYTHON must point to a Python with
# matplotlib, mpmath and scipy; PyCall is built against it.
import Pkg
Pkg.add(["PyCall", "PyPlot"])
Pkg.build("PyCall")
url = "https://github.com/byuflowlab/"
packages = ["AirfoilPrep.jl", "FLOWVLM", "FLOWNoise", "BPM.jl", "FLOWVPM.jl", "FLOWUnsteady"]
Pkg.add([Pkg.PackageSpec(; url = url * name) for name in packages])
import FLOWUnsteady as uns
println("FLOWUnsteady loaded, database at ", uns.def_data_path)
