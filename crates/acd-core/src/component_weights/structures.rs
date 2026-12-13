//! Wing box and fuselage shell from the structures module ([`crate::structures`]) as a
//! component buildup entry, `method = "structures"`.
//!
//! Only the two structural items are produced (wing box, fuselage shell); the rest of the
//! airplane is not estimated, so this entry is meant to be read next to a full method or used
//! through `[structures] use_in_sizing`. First-pass limits apply: no buckling, torsion or
//! shear-web sizing, one load case (see `structures.rs`).
//!
//! `inputs` (the books' units for the weight and area, like the other methods): `w_to` (lb) and
//! `s_w` (ft2), set from the sized design when `from_sizing = true`; `structures` (a
//! `[structures]`-style table, defaults if absent; a project's own `[structures]` table is used
//! when it is absent here); `loads` (a `[loads]`-style table, the project's `[loads]` when
//! absent); `n_limit` (overrides both); `cl_max` (clean maximum lift coefficient for the gust
//! line of the V-n diagram, default 1.4, the sized design's `cl_max_clean` when
//! `from_sizing = true`).

use super::{Buildup, Group};
use crate::loads::LoadsSpec;
use crate::structures::StructuresSpec;
use serde::Deserialize;

const LB_PER_KG: f64 = 1.0 / 0.453_592_37;
const KG_PER_LB: f64 = 0.453_592_37;
const M2_PER_FT2: f64 = 0.092_903_04;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    /// Takeoff weight (lb).
    pub w_to: f64,
    /// Wing area (ft2).
    pub s_w: f64,
    #[serde(default)]
    pub structures: StructuresSpec,
    #[serde(default)]
    pub loads: Option<LoadsSpec>,
    #[serde(default)]
    pub n_limit: Option<f64>,
    #[serde(default = "d_clmax")]
    pub cl_max: f64,
}

fn d_clmax() -> f64 {
    1.4
}

pub fn estimate(i: &Inputs) -> Result<Buildup, String> {
    let w0 = i.w_to * KG_PER_LB;
    let s = i.s_w * M2_PER_FT2;
    if !(w0 > 0.0 && s > 0.0) {
        return Err("structures method needs positive w_to and s_w".into());
    }
    let n = match (i.n_limit.or(i.structures.n_limit), &i.loads) {
        (Some(n), _) => Some(n),
        (None, Some(l)) => {
            crate::structures_weight::gust_limit(l, w0, w0 * crate::atmosphere::G0 / s, i.cl_max)
        }
        (None, None) => None,
    };
    let r = i.structures.size(w0, s, n)?;
    let mut b = Buildup::new("structures");
    b.push(
        "Wing box (bending material x non-optimum factor)",
        Group::Structure,
        r.wing.box_kg * LB_PER_KG,
        "structures.rs, Nicolai Ch. 19",
    );
    if let Some(f) = &r.fuselage {
        b.push(
            "Fuselage shell",
            Group::Structure,
            f.shell_kg * LB_PER_KG,
            "structures.rs thin shell, hoop or bending",
        );
    }
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_structures_module() {
        let i = Inputs {
            w_to: 3000.0,
            s_w: 170.0,
            structures: StructuresSpec {
                fuselage_length_m: Some(8.0),
                fuselage_diameter_m: Some(1.3),
                ..Default::default()
            },
            loads: None,
            n_limit: Some(3.8),
            cl_max: 1.4,
        };
        let b = estimate(&i).unwrap();
        let r = i
            .structures
            .size(3000.0 * KG_PER_LB, 170.0 * M2_PER_FT2, Some(3.8))
            .unwrap();
        assert!((b.total_lb() - r.total_kg * LB_PER_KG).abs() < 1e-9);
        assert_eq!(b.components.len(), 2);
    }

    #[test]
    fn needs_a_load_factor() {
        let i: Inputs = toml::from_str("w_to = 3000.0\ns_w = 170.0\n").unwrap();
        assert!(estimate(&i).is_err());
    }
}
