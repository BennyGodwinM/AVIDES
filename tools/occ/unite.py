"""Fuse the separate solids of an acd-oml smooth STEP into one solid (OpenCASCADE).

usage: python3 -I unite.py airframe_smooth.step airframe_united.step

Needs `pip install cadquery-ocp`. Fuses every solid with BRepAlgoAPI_Fuse, merges coplanar and
co-cylindrical faces with ShapeUpgrade_UnifySameDomain, checks the result with BRepCheck_Analyzer
and writes a STEP file. Exit code 0 when a file was written and is valid, 2 when it was written
but OpenCASCADE reports it invalid or not a single solid, 1 on failure.
"""
import sys

try:
    from OCP.STEPControl import STEPControl_Reader, STEPControl_Writer, STEPControl_AsIs
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Fuse
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.ShapeUpgrade import ShapeUpgrade_UnifySameDomain
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopAbs import TopAbs_SOLID
    from OCP.TopoDS import TopoDS
    from OCP.collections import List_TopoDS_Shape
    from OCP.GProp import GProp_GProps
    from OCP.BRepGProp import BRepGProp
except ImportError as e:
    print("cannot import OpenCASCADE (pip install cadquery-ocp): " + str(e), file=sys.stderr)
    sys.exit(1)


def solids(shape):
    out = []
    ex = TopExp_Explorer(shape, TopAbs_SOLID)
    while ex.More():
        out.append(TopoDS.Solid(ex.Current()))
        ex.Next()
    return out


def volume(shape):
    gp = GProp_GProps()
    BRepGProp.VolumeProperties_s(shape, gp)
    return gp.Mass()


def main(argv):
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 1
    src, dst = argv[1], argv[2]
    r = STEPControl_Reader()
    if r.ReadFile(src) != IFSelect_RetDone:
        print("cannot read " + src, file=sys.stderr)
        return 1
    r.TransferRoots()
    parts = solids(r.OneShape())
    if not parts:
        print("no solids in " + src, file=sys.stderr)
        return 1
    print("input solids:", len(parts), " sum of volumes mm3: %.0f" % sum(volume(s) for s in parts))
    fuse = BRepAlgoAPI_Fuse()
    args, tools = List_TopoDS_Shape(), List_TopoDS_Shape()
    args.Append(parts[0])
    for s in parts[1:]:
        tools.Append(s)
    fuse.SetArguments(args)
    fuse.SetTools(tools)
    fuse.SetRunParallel(True)
    fuse.SetNonDestructive(True)
    fuse.Build()
    if not fuse.IsDone():
        print("boolean fuse failed", file=sys.stderr)
        return 1
    shape = fuse.Shape()
    u = ShapeUpgrade_UnifySameDomain(shape, True, True, True)
    u.Build()
    shape = u.Shape()
    out = solids(shape)
    valid = BRepCheck_Analyzer(shape).IsValid()
    print("united solids:", len(out), " valid:", valid, " volume mm3: %.0f" % volume(shape))
    w = STEPControl_Writer()
    w.Transfer(shape, STEPControl_AsIs)
    if w.Write(dst) != IFSelect_RetDone:
        print("cannot write " + dst, file=sys.stderr)
        return 1
    print("wrote " + dst)
    return 0 if (valid and len(out) == 1) else 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
