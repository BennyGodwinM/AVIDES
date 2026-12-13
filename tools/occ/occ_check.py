"""Load an acd-oml STEP file in OpenCASCADE (pip install cadquery-ocp) and report validity.

usage: python3 -I occ_check.py airframe_smooth.step
"""
import sys
from OCP.STEPControl import STEPControl_Reader
from OCP.IFSelect import IFSelect_RetDone
from OCP.BRepCheck import BRepCheck_Analyzer
from OCP.TopExp import TopExp_Explorer
from OCP.TopAbs import TopAbs_SOLID, TopAbs_FACE, TopAbs_SHELL
from OCP.TopoDS import TopoDS
from OCP.BRep import BRep_Tool
from OCP.BRepAdaptor import BRepAdaptor_Surface
from OCP.GeomAbs import GeomAbs_Plane, GeomAbs_BSplineSurface, GeomAbs_Cylinder
from OCP.GProp import GProp_GProps
from OCP.BRepGProp import BRepGProp
from OCP.BRepBndLib import BRepBndLib
from OCP.Bnd import Bnd_Box
from collections import Counter
path=sys.argv[1]
r=STEPControl_Reader()
st=r.ReadFile(path)
print("read status ok:", st==IFSelect_RetDone)
n=r.TransferRoots()
print("roots transferred:", n)
shape=r.OneShape()
ex=TopExp_Explorer(shape,TopAbs_SOLID)
bad=0; tot=0; kinds=Counter(); nf=0
while ex.More():
    s=TopoDS.Solid(ex.Current()); tot+=1
    a=BRepCheck_Analyzer(s)
    gp=GProp_GProps(); BRepGProp.VolumeProperties_s(s,gp)
    ok=a.IsValid()
    if not ok or gp.Mass()<=0:
        bad+=1; print("INVALID/neg-volume solid", tot, ok, gp.Mass())
    fe=TopExp_Explorer(s,TopAbs_FACE)
    while fe.More():
        f=TopoDS.Face(fe.Current()); nf+=1
        kinds[BRepAdaptor_Surface(f).GetType().name]+=1
        fe.Next()
    ex.Next()
print("solids",tot,"invalid",bad,"faces",nf,dict(kinds))
b=Bnd_Box(); BRepBndLib.Add_s(shape,b)
lo,hi=b.CornerMin(),b.CornerMax(); print("bbox mm",[round(v,1) for v in (lo.X(),lo.Y(),lo.Z(),hi.X(),hi.Y(),hi.Z())])
from OCP.ShapeAnalysis import ShapeAnalysis_ShapeTolerance
t=ShapeAnalysis_ShapeTolerance(); print("max tol mm", t.Tolerance(shape,1), "avg", t.Tolerance(shape,0))
print("whole-shape valid:", BRepCheck_Analyzer(shape).IsValid())
gp=GProp_GProps(); BRepGProp.VolumeProperties_s(shape,gp); print("volume mm3",gp.Mass())
gp=GProp_GProps(); BRepGProp.SurfaceProperties_s(shape,gp); print("area mm2",gp.Mass())
