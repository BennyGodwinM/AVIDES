"""tools/occ/unite.py: the OpenCASCADE fuse behind `acd oml --formats step-united` (skipped without cadquery-ocp)."""

import importlib.util
from pathlib import Path

import pytest

pytest.importorskip("OCP")
from OCP.BRepPrimAPI import BRepPrimAPI_MakeBox, BRepPrimAPI_MakeCylinder  # noqa: E402
from OCP.gp import gp_Ax2, gp_Dir, gp_Pnt  # noqa: E402

SCRIPT = Path(__file__).parents[2] / "tools" / "occ" / "unite.py"
spec = importlib.util.spec_from_file_location("unite", SCRIPT)
unite = importlib.util.module_from_spec(spec)
spec.loader.exec_module(unite)


def box(x, y, z, dx, dy, dz):
    return BRepPrimAPI_MakeBox(gp_Pnt(x, y, z), dx, dy, dz).Solid()


def test_overlapping_solids_fuse_to_one_valid_solid():
    r = unite.try_fuse(box(0, 0, 0, 10, 10, 10), box(5, 5, 5, 10, 10, 10))
    assert r is not None and unite.valid(r)
    assert abs(unite.volume(r) - (2000 - 125)) < 1.0


def test_face_sharing_solids_fuse():
    r = unite.try_fuse(box(0, 0, 0, 10, 10, 10), box(10, 0, 0, 10, 10, 10))
    assert r is not None and len(unite.solids(r)) == 1
    assert abs(unite.volume(r) - 2000) < 1.0


def test_disjoint_solids_stay_separate():
    assert unite.try_fuse(box(0, 0, 0, 10, 10, 10), box(50, 0, 0, 10, 10, 10)) is None


def test_build_groups_touching_parts_and_keeps_the_rest():
    parts = [
        ("Fuselage", box(0, 0, 0, 100, 20, 20)),
        ("Wing", box(40, -50, 5, 20, 120, 4)),
        ("Main gear", box(40, 0, -30, 5, 5, 10)),
    ]
    groups = unite.build(parts)
    assert sorted(len(g[0]) for g in groups) == [1, 2]
    assert all(unite.valid(g[1]) for g in groups)


def test_rotor_names_are_never_fused():
    assert unite.ROTATING.search("Rotor (left)")
    assert unite.ROTATING.search("Lift rotor R1")
    assert unite.ROTATING.search("Rotor 1 blade 2")
    assert not unite.ROTATING.search("Nacelle (left)")
    disc = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 0), gp_Dir(1, 0, 0)), 30, 1).Solid()
    groups, rotating = unite.unite([("Fuselage", box(0, 0, 0, 10, 10, 10)), ("Rotor (left)", disc)])
    assert len(groups) == 1 and len(rotating) == 1
