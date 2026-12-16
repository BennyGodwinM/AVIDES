"""Fuse the solids of an acd-oml smooth STEP into as few valid solids as possible (OpenCASCADE).

usage: python3 -I unite.py airframe_smooth.step airframe_united.step

Needs `pip install cadquery-ocp`. The airframe solids (wings, fuselage, nacelles, pylons, tails, pods, gear) are fused
one at a time, largest first (booms last), each into the group it touches, with BRepAlgoAPI_Fuse. A fuse is accepted only if
OpenCASCADE reports the result valid, it is a single solid and its volume is consistent with the two inputs;
otherwise the fuse is retried with a growing fuzzy value (0.01 mm up to 1 mm), with the arguments swapped, and
a ShapeFix pass, and if every attempt fails the solid stays separate. Rotor discs and blades are never fused:
they are rotating parts (a rotor disk is a virtual actuator disk, a thin cylinder that is a sketch of the swept
area, not material), so they are written as separate solids next to the airframe. Landing gear that does not touch
the airframe (it hangs clear of the fuselage) stays separate by itself. The rotor booms of the lift+cruise layouts are
joined to the wing by pylons in the model, so they fuse into the airframe solid. Faces on the same plane or cylinder are merged with
ShapeUpgrade_UnifySameDomain. The result is checked with BRepCheck_Analyzer (and volume > 0 per solid).

Exit code 0 when a file was written, every solid in it is valid and the airframe (everything but rotors and
disconnected gear) is a single solid; 2 when it was written but that does not hold; 1 on failure.
"""

import re
import sys
from pathlib import Path

try:
    from OCP.Bnd import Bnd_Box
    from OCP.BRep import BRep_Builder
    from OCP.BRepAlgoAPI import BRepAlgoAPI_Cut, BRepAlgoAPI_Fuse
    from OCP.BRepBndLib import BRepBndLib
    from OCP.BRepCheck import BRepCheck_Analyzer
    from OCP.BRepExtrema import BRepExtrema_DistShapeShape
    from OCP.BRepGProp import BRepGProp
    from OCP.GProp import GProp_GProps
    from OCP.IFSelect import IFSelect_RetDone
    from OCP.ShapeFix import ShapeFix_Shape
    from OCP.ShapeUpgrade import ShapeUpgrade_UnifySameDomain
    from OCP.STEPControl import STEPControl_AsIs, STEPControl_Reader, STEPControl_Writer
    from OCP.TopAbs import TopAbs_SOLID
    from OCP.TopExp import TopExp_Explorer
    from OCP.TopoDS import TopoDS, TopoDS_Compound

    try:  # older cadquery-ocp
        from OCP.collections import List_TopoDS_Shape
    except ImportError:  # cadquery-ocp 7.9 and later renamed it
        from OCP.TopTools import TopTools_ListOfShape as List_TopoDS_Shape
except ImportError as e:
    print(
        "cannot import OpenCASCADE (pip install cadquery-ocp): " + str(e),
        file=sys.stderr,
    )
    sys.exit(1)

FUZZ_MM = (0.0, 0.01, 0.05, 0.2, 0.5, 1.0)
ROTATING = re.compile(r"rotor|blade|propeller|prop disk|lift fan", re.IGNORECASE)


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


def valid(shape):
    return BRepCheck_Analyzer(shape).IsValid()


def bbox(shape, gap=0.0):
    b = Bnd_Box()
    BRepBndLib.Add_s(shape, b)
    b.SetGap(gap)
    return b


def fuse(a, b, fuzz):
    f = BRepAlgoAPI_Fuse()
    la, lb = List_TopoDS_Shape(), List_TopoDS_Shape()
    la.Append(a)
    lb.Append(b)
    f.SetArguments(la)
    f.SetTools(lb)
    f.SetRunParallel(True)
    f.SetNonDestructive(True)
    if fuzz > 0:
        f.SetFuzzyValue(fuzz)
    f.Build()
    return f.Shape() if f.IsDone() else None


def consistent(a, b, r, va, vb, fuzz):
    """The fuse r of a and b lost no material: vol(r) = vol(a) + vol(b - a) or = vol(b) + vol(a - b).

    A boolean can return a valid, single solid that silently lacks part of an operand (half a wing), which neither
    BRepCheck nor the solid count notices. The cuts are independent operations, so they expose it. One of the two
    identities holding is enough: a cut can fail on its own (the cut of the fuselage by the wing is the usual one)."""
    vr = volume(r)
    for x, y, vx in ((a, b, va), (b, a, vb)):
        c = BRepAlgoAPI_Cut()
        ly, lx = List_TopoDS_Shape(), List_TopoDS_Shape()
        ly.Append(y)
        lx.Append(x)
        c.SetArguments(ly)
        c.SetTools(lx)
        if fuzz > 0:
            c.SetFuzzyValue(
                fuzz
            )  # without it the cut can miss an intersection that the fuzzy fuse found
        c.Build()
        if c.IsDone() and abs(vx + volume(c.Shape()) - vr) <= 4e-3 * vr:
            return True
    return False


def unify(shape):
    u = ShapeUpgrade_UnifySameDomain(shape, True, True, True)
    u.Build()
    return u.Shape()


def try_fuse(a, b):
    """Fuse two solids into one valid solid, or return None (the solids do not touch or no attempt was clean)."""
    d = BRepExtrema_DistShapeShape(a, b)
    d.Perform()
    if d.IsDone() and d.Value() > 2.0 * FUZZ_MM[-1]:
        return None  # farther apart than any fuzzy value bridges
    va, vb = volume(a), volume(b)
    lo, hi = (
        max(va, vb) * 0.98,
        (va + vb) * 1.01,
    )  # volume integrals of B-spline solids are good to ~0.5%
    for fuzz in FUZZ_MM:
        for x, y in ((a, b), (b, a)):
            r = fuse(x, y, fuzz)
            if r is None:
                continue
            parts = solids(r)
            vr = volume(r)
            if (
                len(parts) == 2
                and abs(vr - (va + vb)) <= 5e-3 * (va + vb)
                and fuzz == 0.0
            ):
                return None  # clean result with two solids: they do not overlap
            if len(parts) != 1 or not lo <= vr <= hi:
                continue
            if not consistent(a, b, r, va, vb, fuzz):
                continue
            r = unify(r)
            parts = solids(r)
            if len(parts) != 1:
                continue
            if not valid(r):
                fx = ShapeFix_Shape(r)
                fx.Perform()
                r = fx.Shape()
                parts = solids(r)
                if len(parts) != 1 or not valid(r):
                    continue
            if volume(r) <= 0:
                continue
            return parts[0]
    return None


def read_parts(src):
    r = STEPControl_Reader()
    if r.ReadFile(src) != IFSelect_RetDone:
        return None
    r.TransferRoots()
    parts = solids(r.OneShape())
    try:
        text = Path(src).read_text(errors="replace")
    except OSError:
        text = ""
    names = re.findall(r"MANIFOLD_SOLID_BREP\('([^']*)'", text)
    if len(names) != len(parts):
        names = [f"solid {i + 1}" for i in range(len(parts))]
    return list(zip(names, parts))


def build(body):
    """Fuse `body` ([(name, solid)]) in the given order. Returns [[names, solid]] groups."""
    groups = []
    for name, s in body:
        cur = [[name], s]
        # fuse into every group it touches; merged groups are removed from the list
        merged_any = True
        while merged_any:
            merged_any = False
            for g in list(groups):
                if bbox(g[1], 0.5).IsOut(bbox(cur[1], 0.5)):
                    continue
                r = try_fuse(g[1], cur[1])
                if r is not None:
                    groups.remove(g)
                    cur = [g[0] + cur[0], r]
                    merged_any = True
                    break
        groups.append(cur)
    return groups


def touching_pairs(groups):
    """Number of group pairs closer than 0.5 mm: they should have fused, so a fuse went wrong."""
    n = 0
    for i, a in enumerate(groups):
        for b in groups[i + 1 :]:
            if bbox(a[1], 0.5).IsOut(bbox(b[1], 0.5)):
                continue
            d = BRepExtrema_DistShapeShape(a[1], b[1])
            d.Perform()
            if d.IsDone() and d.Value() < 0.5:
                n += 1
    return n


def unite(parts):
    """parts: [(name, solid)]. Returns (airframe_groups, rotating); groups are [names, solid].

    A boolean can fail only for one order of operands (a nacelle that fuses with the bare wing but not with the
    wing already fused to the fuselage), so when two pieces that touch stayed apart the fuse is repeated in other
    orders (largest first, smallest first, largest last) and the order with the fewest such pairs is kept."""
    rotating = [p for p in parts if ROTATING.search(p[0])]
    # Largest first, but rotor and tail booms last: a boom is a long thin solid that touches the airframe only
    # through its pylons, and fusing it before the wing is in place makes the booleans very slow or fail.
    body = sorted(
        (p for p in parts if not ROTATING.search(p[0])),
        key=lambda p: (bool(re.search(r"boom", p[0], re.IGNORECASE)), -volume(p[1])),
    )
    orders = [body, body[::-1], body[1:] + body[:1]]
    best = None
    for o in orders:
        groups = build(o)
        bad = touching_pairs(groups)
        if best is None or (bad, len(groups)) < (best[0], len(best[1])):
            best = (bad, groups)
        if bad == 0:
            break
    return best[1], rotating


def main(argv):
    if len(argv) != 3:
        print(__doc__, file=sys.stderr)
        return 1
    src, dst = argv[1], argv[2]
    parts = read_parts(src)
    if parts is None:
        print("cannot read " + src, file=sys.stderr)
        return 1
    if not parts:
        print("no solids in " + src, file=sys.stderr)
        return 1
    v_in = sum(volume(s) for _, s in parts)
    print(f"input solids: {len(parts)}  sum of volumes mm3: {v_in:.0f}")
    groups, rotating = unite(parts)
    groups.sort(key=lambda g: -volume(g[1]))
    comp = TopoDS_Compound()
    bld = BRep_Builder()
    bld.MakeCompound(comp)
    ok = True
    for names, s in groups:
        bld.Add(comp, s)
        ok = ok and valid(s) and volume(s) > 0
    for _, s in rotating:
        bld.Add(comp, s)
        ok = ok and valid(s) and volume(s) > 0
    # Pieces smaller than the main airframe that stayed separate: gear that hangs clear of the fuselage etc.
    main_group = groups[0]
    loose = groups[1:]
    out_n = len(groups) + len(rotating)
    v_out = sum(volume(s) for _, s in groups + rotating)
    print(f"united solids: {out_n}  valid: {ok}  volume mm3: {v_out:.0f}")
    print(
        f"airframe solid: {len(main_group[0])} parts fused ({', '.join(sorted(set(main_group[0])))})"
    )
    if loose:
        print(
            "kept separate (no contact with the airframe): "
            + "; ".join("+".join(g[0]) for g in loose)
        )
    if rotating:
        print("kept separate (rotating parts): " + "; ".join(n for n, _ in rotating))
    w = STEPControl_Writer()
    w.Transfer(comp, STEPControl_AsIs)
    if w.Write(dst) != IFSelect_RetDone:
        print("cannot write " + dst, file=sys.stderr)
        return 1
    print("wrote " + dst)
    # Only landing gear may stay loose (it can hang clear of the airframe in the model); any other loose airframe
    # solid (a rotor boom included: the model joins it to the wing with pylons) means the fuse failed there.
    bad_loose = [
        g for g in loose if not all(re.search(r"gear", n, re.IGNORECASE) for n in g[0])
    ]
    return 0 if (ok and not bad_loose) else 2


if __name__ == "__main__":
    sys.exit(main(sys.argv))
