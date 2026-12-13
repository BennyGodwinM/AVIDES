//! STEP export (ISO 10303-21, AP214 automotive_design) of the OML.
//!
//! **Geometry kind: faceted B-rep, not smooth.** Each part (lifting surface, body, rotor disk,
//! tire) becomes one `FACETED_BREP` solid whose `CLOSED_SHELL` is the same triangle mesh that the
//! STL export writes: one planar `FACE_SURFACE` (a `FACE` subtype carrying a `PLANE`, which OpenCASCADE requires) with a
//! `FACE_OUTER_BOUND` over a `POLY_LOOP` per triangle.
//! The triangles are the 3D-print/CFD mesh, so no splines or fitted surfaces are produced and a
//! CAD system sees a faceted solid it cannot re-blend. Coincident vertices are welded, degenerate
//! triangles are dropped, and every point is written once. Units are millimetres.

use crate::mesh::{airframe_parts, Mesh};
use crate::model::Airframe;
use std::collections::HashMap;

/// Weld coincident vertices (1 nm in model metres) and drop degenerate triangles.
fn weld(m: &Mesh) -> (Vec<[f64; 3]>, Vec<[usize; 3]>) {
    let mut map: HashMap<[i64; 3], usize> = HashMap::new();
    let mut pts: Vec<[f64; 3]> = Vec::new();
    let mut idx = Vec::with_capacity(m.v.len());
    for p in &m.v {
        let key = [
            (p[0] * 1e9).round() as i64,
            (p[1] * 1e9).round() as i64,
            (p[2] * 1e9).round() as i64,
        ];
        let i = *map.entry(key).or_insert_with(|| {
            pts.push(*p);
            pts.len() - 1
        });
        idx.push(i);
    }
    let mut tris = Vec::new();
    for t in &m.t {
        let (a, b, c) = (idx[t[0] as usize], idx[t[1] as usize], idx[t[2] as usize]);
        if a != b && b != c && a != c {
            tris.push([a, b, c]);
        }
    }
    (pts, tris)
}

fn esc(s: &str) -> String {
    s.replace('\'', "''").replace('\\', "\\\\")
}

/// STEP file text for the airframe: one faceted solid per part, coordinates in millimetres.
pub fn step(af: &Airframe, rotors: bool, gear: bool) -> String {
    let parts = airframe_parts(af, rotors, gear);
    let mut n = 0usize;
    let mut body = String::new();
    let mut put = |s: String| -> usize {
        n += 1;
        body += &format!("#{n}={s};\n");
        n
    };
    let app = put("APPLICATION_CONTEXT('automotive design')".into());
    put(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard','automotive_design',2000,#{app})"
    ));
    let pctx = put(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let pdctx = put(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    let len = put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let ang = put("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let sol = put("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let unc = put(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-03),#{len},'distance_accuracy_value','')"
    ));
    let ctx = put(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{unc}))GLOBAL_UNIT_ASSIGNED_CONTEXT((#{len},#{ang},#{sol}))REPRESENTATION_CONTEXT('acd-oml','3D'))"
    ));
    let o = put("CARTESIAN_POINT('',(0.,0.,0.))".into());
    let dz = put("DIRECTION('',(0.,0.,1.))".into());
    let dx = put("DIRECTION('',(1.,0.,0.))".into());
    let axis = put(format!("AXIS2_PLACEMENT_3D('',#{o},#{dz},#{dx})"));
    for (pi, part) in parts.iter().enumerate() {
        let (pts, tris) = weld(&part.mesh);
        let ids: Vec<usize> = pts
            .iter()
            .map(|p| {
                put(format!(
                    "CARTESIAN_POINT('',({:.6},{:.6},{:.6}))",
                    p[0] * 1000.0,
                    p[1] * 1000.0,
                    p[2] * 1000.0
                ))
            })
            .collect();
        let mut faces = Vec::with_capacity(tris.len());
        for t in &tris {
            let l = put(format!(
                "POLY_LOOP('',(#{},#{},#{}))",
                ids[t[0]], ids[t[1]], ids[t[2]]
            ));
            let b = put(format!("FACE_OUTER_BOUND('',#{l},.T.)"));
            // FACE_SURFACE (a FACE subtype) with the triangle's plane; OpenCASCADE ignores a bare FACE
            let (p0, p1, p2) = (pts[t[0]], pts[t[1]], pts[t[2]]);
            let u = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
            let w = [p2[0] - p0[0], p2[1] - p0[1], p2[2] - p0[2]];
            let nn = [
                u[1] * w[2] - u[2] * w[1],
                u[2] * w[0] - u[0] * w[2],
                u[0] * w[1] - u[1] * w[0],
            ];
            let unit = |v: [f64; 3]| {
                let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-300);
                [v[0] / l, v[1] / l, v[2] / l]
            };
            let (nn, uu) = (unit(nn), unit(u));
            let nd = put(format!(
                "DIRECTION('',({:.9},{:.9},{:.9}))",
                nn[0], nn[1], nn[2]
            ));
            let ud = put(format!(
                "DIRECTION('',({:.9},{:.9},{:.9}))",
                uu[0], uu[1], uu[2]
            ));
            let pl = put(format!("AXIS2_PLACEMENT_3D('',#{},#{nd},#{ud})", ids[t[0]]));
            let sf = put(format!("PLANE('',#{pl})"));
            faces.push(put(format!("FACE_SURFACE('',(#{b}),#{sf},.T.)")));
        }
        let list = faces
            .iter()
            .map(|f| format!("#{f}"))
            .collect::<Vec<_>>()
            .join(",");
        let shell = put(format!("CLOSED_SHELL('',({list}))"));
        let name = esc(&part.name);
        let brep = put(format!("FACETED_BREP('{name}',#{shell})"));
        let rep = put(format!(
            "ADVANCED_BREP_SHAPE_REPRESENTATION('{name}',(#{brep},#{axis}),#{ctx})"
        ));
        let prod = put(format!("PRODUCT('P{pi}','{name}','',(#{pctx}))"));
        let form = put(format!("PRODUCT_DEFINITION_FORMATION('','',#{prod})"));
        let pd = put(format!("PRODUCT_DEFINITION('design','',#{form},#{pdctx})"));
        let pds = put(format!("PRODUCT_DEFINITION_SHAPE('','',#{pd})"));
        put(format!("SHAPE_DEFINITION_REPRESENTATION(#{pds},#{rep})"));
        put(format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,(#{prod}))"
        ));
    }
    format!(
        "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('acd-oml {} faceted B-rep, units mm'),'2;1');\nFILE_NAME('oml.step','',(''),(''),'acd-oml','acd-oml','');\nFILE_SCHEMA(('AUTOMOTIVE_DESIGN {{ 1 0 10303 214 3 1 1 }}'));\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        esc(&af.name),
        body
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weld_drops_degenerate_and_merges() {
        let m = Mesh {
            v: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.], [0., 0., 0.]],
            t: vec![[0, 1, 2], [3, 1, 2], [0, 3, 1]],
        };
        let (p, t) = weld(&m);
        assert_eq!(p.len(), 3);
        assert_eq!(t.len(), 2);
    }
}
