//! IGES 5.3 export of the OML.
//!
//! **Geometry kind: faceted surface set, not a solid and not smooth.** Every mesh triangle is
//! written as an Entity 128 rational B-spline surface of degree 1 x 1 (a bilinear patch whose
//! fourth corner repeats the third, so it is an exact planar triangle). There is no trimming,
//! topology or solid (no Entity 186), so a CAD system imports a set of disconnected surface
//! patches that it can sew. Use the STEP export when a solid is needed. Units are millimetres.

use crate::mesh::airframe_parts;
use crate::model::Airframe;

fn hollerith(s: &str) -> String {
    format!("{}H{}", s.len(), s)
}

/// Pack `text` into 80 column records of `width` data columns, tagged with `tag` and sequence.
fn records(text: &str, width: usize, tag: char, seq: &mut usize, out: &mut String) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let mut j = (i + width).min(b.len());
        if j < b.len() {
            // break after a delimiter where possible
            if let Some(k) = b[i..j].iter().rposition(|&c| c == b',') {
                j = i + k + 1;
            }
        }
        *seq += 1;
        out.push_str(&format!(
            "{:<w$}{}{:>7}\n",
            std::str::from_utf8(&b[i..j]).unwrap(),
            tag,
            seq,
            w = 72
        ));
        i = j;
    }
}

/// IGES file text, coordinates in millimetres.
pub fn iges(af: &Airframe, rotors: bool, gear: bool) -> String {
    let mut de = String::new();
    let mut pd = String::new();
    let mut ents = 0usize;
    let mut pseq = 0usize;
    for part in airframe_parts(af, rotors, gear) {
        let label: String = part
            .name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(8)
            .collect();
        for t in &part.mesh.t {
            let p: Vec<[f64; 3]> = t.iter().map(|&i| part.mesh.v[i as usize]).collect();
            // control points, u fastest: (0,0) (1,0) (0,1) (1,1) with (1,1) = (0,1)... a triangle a,b,c
            let cp = [p[0], p[1], p[2], p[2]];
            let mut s = String::from("128,1,1,1,1,0,0,1,0,0,0.,0.,1.,1.,0.,0.,1.,1.,1.,1.,1.,1.");
            for q in cp {
                s += &format!(
                    ",{:.6},{:.6},{:.6}",
                    q[0] * 1000.0,
                    q[1] * 1000.0,
                    q[2] * 1000.0
                );
            }
            s += ",0.,1.,0.,1.;";
            let start = pseq + 1;
            let mut block = String::new();
            // parameter lines carry the DE pointer in columns 66-72
            let mut tmp = String::new();
            let mut sq = pseq;
            records(&s, 64, 'P', &mut sq, &mut tmp);
            let nlines = sq - pseq;
            for (k, line) in tmp.lines().enumerate() {
                let data = &line[..64];
                block += &format!(
                    "{:<64} {:>7}P{:>7}\n",
                    data.trim_end(),
                    ents * 2 + 1,
                    start + k
                );
            }
            pseq = sq;
            pd += &block;
            let d1 = ents * 2 + 1;
            de += &format!(
                "{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}D{:>7}\n",
                128, start, 0, 0, 0, 0, 0, 0, "00000000", d1
            );
            de += &format!(
                "{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}D{:>7}\n",
                128,
                0,
                0,
                nlines,
                0,
                "",
                "",
                label,
                0,
                d1 + 1
            );
            ents += 1;
        }
    }
    let mut out = String::new();
    let mut sq = 0;
    records(
        &format!("acd-oml {} faceted surface set, units mm", af.name),
        72,
        'S',
        &mut sq,
        &mut out,
    );
    let global = format!(
        "1H,,1H;,{},{},{},{},32,38,6,308,15,{},1.,2,2HMM,1,0.01,{},1e-06,1e4,{},{},11,0;",
        hollerith("acd-oml"),
        hollerith("oml.igs"),
        hollerith("acd-oml"),
        hollerith("0.1"),
        hollerith("acd-oml"),
        hollerith("20260101.000000"),
        hollerith("acd-oml"),
        hollerith("acd-oml"),
    );
    let mut gs = 0;
    records(&global, 72, 'G', &mut gs, &mut out);
    let g_lines = gs;
    out += &de;
    out += &pd;
    let d_lines = ents * 2;
    out += &format!(
        "S{:07}G{:07}D{:07}P{:07}{:>40}T{:>7}\n",
        sq, g_lines, d_lines, pseq, "", 1
    );
    out
}
