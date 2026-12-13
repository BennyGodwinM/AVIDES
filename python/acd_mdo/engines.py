"""Engine catalog and rubber-engine scaling, mirroring ``acd-core/src/engine_catalog.rs``.

The catalog is the same bundled TOML the Rust engine embeds (``data/engines/catalog.toml``). It is
found next to the repository (``<repo>/data/engines``), in the installed package's ``data`` folder,
or at the path in ``ACD_ENGINE_CATALOG``.

Scaling laws: Raymer, *Aircraft Design: A Conceptual Approach* 6e, Eqs. (10.1) to (10.3) for jets
(``L ~ SF^0.4``, ``D ~ SF^0.5``, ``W ~ SF^1.1``); Nicolai and Carichner Vol. 1, Eqs. (18.1) to
(18.4) with n = 1 for shaft engines and for the weight range n = 0.8 to 1.3; SFC does not change
with size (Raymer, Nicolai Eq. 18.2, Mattingly's thrust scale factor). Selecting an engine is
report-only: it never changes the sizing.
"""

from __future__ import annotations

import os
from functools import lru_cache
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - Python < 3.11
    import tomli as tomllib  # type: ignore

RAYMER_LENGTH, RAYMER_DIAMETER, RAYMER_WEIGHT = 0.4, 0.5, 1.1
NICOLAI_N_LOW, NICOLAI_N_HIGH = 0.8, 1.3
SF_COMFORT = (0.7, 1.4)
SHAFT = ("turboprop", "piston")
KIND_FOR = {
    "high_bypass": ("high_bypass_turbofan",),
    "low_bypass_dry": ("low_bypass_turbofan",),
    "low_bypass_max": ("low_bypass_turbofan",),
    "turbojet": ("turbojet",),
    "propeller": ("turboprop", "piston"),
}


def _catalog_path() -> Path:
    env = os.environ.get("ACD_ENGINE_CATALOG")
    if env:
        return Path(env)
    here = Path(__file__).resolve()
    for cand in (here.parents[2] / "data" / "engines" / "catalog.toml", here.parent / "data" / "engines" / "catalog.toml"):
        if cand.exists():
            return cand
    raise FileNotFoundError("engine catalog not found; set ACD_ENGINE_CATALOG to data/engines/catalog.toml")


@lru_cache(maxsize=1)
def catalog() -> dict[str, dict]:
    with open(_catalog_path(), "rb") as f:
        return {e["id"]: e for e in tomllib.load(f)["engine"]}


def find(engine_id: str) -> dict:
    e = catalog().get(str(engine_id).lower())
    if e is None:
        raise KeyError(f"propulsion.engine {engine_id!r} is not in the engine catalog (see `acd engines`)")
    return e


def check_selection(prop: dict) -> None:
    """Raise ``ValueError`` if ``prop['engine']`` is unknown or does not fit ``prop['kind']``."""
    if not prop.get("engine"):
        return
    try:
        e = find(prop["engine"])
    except KeyError as ex:
        raise ValueError(ex.args[0]) from None
    if e["kind"] not in KIND_FOR[prop["kind"]]:
        raise ValueError(f"propulsion.engine {e['id']!r} is a {e['kind']}, which does not fit propulsion.kind = {prop['kind']!r}")


def _rating(e: dict, prop: dict) -> tuple[float, float, str]:
    if e["kind"] in SHAFT:
        return e["power_kw"], e["psfc_kg_per_kwh"], "shaft power"
    wants_dry = prop["kind"] == "low_bypass_dry" or (prop["kind"] == "turbojet" and prop.get("military", False))
    if "thrust_dry_kn" in e and wants_dry:
        return e["thrust_dry_kn"], e["sfc_dry_mg_per_ns"], "military (dry) thrust"
    return e["thrust_kn"], e["sfc_mg_per_ns"], ("maximum (afterburning) thrust" if "thrust_dry_kn" in e else "rated thrust")


def scale(prop: dict, required: float, engines: float = 1.0) -> dict:
    """Scale the catalog engine of ``prop`` to ``required`` kN (jets) or kW (shaft) per engine."""
    check_selection(prop)
    e = find(prop["engine"])
    rated, sfc, basis = _rating(e, prop)
    sf = required / rated
    shaft = e["kind"] in SHAFT
    we, le, de = (1.0, 0.5, 0.5) if shaft else (RAYMER_WEIGHT, RAYMER_LENGTH, RAYMER_DIAMETER)
    return {
        "id": e["id"],
        "engines": engines,
        "rating_basis": basis,
        "rating_unit": "kW" if shaft else "kN",
        "reference_rating": rated,
        "required_rating": required,
        "scale_factor": sf,
        "mass_kg": e["mass_kg"] * sf**we,
        "mass_kg_nicolai": None if shaft else (e["mass_kg"] * sf**NICOLAI_N_HIGH, e["mass_kg"] * sf**NICOLAI_N_LOW),
        "length_m": e["length_m"] * sf**le if "length_m" in e else None,
        "diameter_m": e["diameter_m"] * sf**de if "diameter_m" in e else None,
        "sfc": sfc,
        "outside_comfort_range": not (SF_COMFORT[0] <= sf <= SF_COMFORT[1]),
    }
