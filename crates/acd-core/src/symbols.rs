//! Central table of engineering symbols (coefficients, angles, ratios) shared by the UI, the reports and the docs.
//!
//! One entry per quantity. Each can be rendered as rich parts (UI), Unicode text, ASCII (CSV, Excel headers),
//! LaTeX and HTML, so notation is identical everywhere. Add new symbols here, never ad hoc in a tab.

/// A symbol: `base` with optional subscript and superscript, and an optional bar over the base.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Symbol {
    /// Stable lookup key, e.g. `"cd0"`.
    pub id: &'static str,
    /// Main glyph(s), Unicode: `C`, `Λ`, `η`, `W/S`.
    pub base: &'static str,
    pub sub: &'static str,
    pub sup: &'static str,
    /// Bar over the base (q̄, c̄).
    pub bar: bool,
    /// Plain ASCII for CSV and spreadsheets.
    pub ascii: &'static str,
    /// LaTeX math-mode source.
    pub latex: &'static str,
    /// Meaning, for tooltips and the inspector.
    pub name: &'static str,
}

const fn s(
    id: &'static str,
    base: &'static str,
    sub: &'static str,
    sup: &'static str,
    bar: bool,
    ascii: &'static str,
    latex: &'static str,
    name: &'static str,
) -> Symbol {
    Symbol {
        id,
        base,
        sub,
        sup,
        bar,
        ascii,
        latex,
        name,
    }
}

/// The table. Keep sorted by family.
pub const SYMBOLS: &[Symbol] = &[
    // Drag and lift coefficients
    s(
        "cd0",
        "C",
        "D0",
        "",
        false,
        "CD0",
        r"C_{D_0}",
        "zero-lift drag coefficient",
    ),
    s("cd", "C", "D", "", false, "CD", r"C_D", "drag coefficient"),
    s(
        "cdi",
        "C",
        "Di",
        "",
        false,
        "CDi",
        r"C_{D_i}",
        "induced drag coefficient",
    ),
    s("cl", "C", "L", "", false, "CL", r"C_L", "lift coefficient"),
    s(
        "clmax",
        "C",
        "L,max",
        "",
        false,
        "CLmax",
        r"C_{L,\max}",
        "maximum lift coefficient",
    ),
    s(
        "clmax_to",
        "C",
        "L,max,TO",
        "",
        false,
        "CLmax_TO",
        r"C_{L,\max,TO}",
        "maximum lift coefficient, takeoff configuration",
    ),
    s(
        "clmax_ldg",
        "C",
        "L,max,L",
        "",
        false,
        "CLmax_L",
        r"C_{L,\max,L}",
        "maximum lift coefficient, landing configuration",
    ),
    s(
        "cla",
        "C",
        "Lα",
        "",
        false,
        "CLa",
        r"C_{L_\alpha}",
        "lift-curve slope",
    ),
    s(
        "cmalpha",
        "C",
        "mα",
        "",
        false,
        "Cma",
        r"C_{m_\alpha}",
        "pitching-moment slope (static stability)",
    ),
    s(
        "cnbeta",
        "C",
        "nβ",
        "",
        false,
        "Cnb",
        r"C_{n_\beta}",
        "yawing-moment due to sideslip (weathercock stability)",
    ),
    s(
        "clbeta",
        "C",
        "lβ",
        "",
        false,
        "Clb",
        r"C_{l_\beta}",
        "rolling-moment due to sideslip (dihedral effect)",
    ),
    s(
        "cm0",
        "C",
        "m0",
        "",
        false,
        "Cm0",
        r"C_{m_0}",
        "zero-lift pitching-moment coefficient",
    ),
    s(
        "dcd0",
        "ΔC",
        "D0",
        "",
        false,
        "dCD0",
        r"\Delta C_{D_0}",
        "zero-lift drag increment (flaps, gear)",
    ),
    s(
        "k1",
        "k",
        "1",
        "",
        false,
        "k1",
        r"k_1",
        "induced-drag factor",
    ),
    s(
        "k2",
        "k",
        "2",
        "",
        false,
        "k2",
        r"k_2",
        "polar offset factor",
    ),
    s("e", "e", "", "", false, "e", r"e", "Oswald span efficiency"),
    // Geometry
    s("ar", "AR", "", "", false, "AR", r"AR", "aspect ratio"),
    s(
        "lambda_le",
        "Λ",
        "LE",
        "",
        false,
        "sweep_LE",
        r"\Lambda_{LE}",
        "leading-edge sweep",
    ),
    s(
        "lambda_c4",
        "Λ",
        "c/4",
        "",
        false,
        "sweep_c4",
        r"\Lambda_{c/4}",
        "quarter-chord sweep",
    ),
    s(
        "taper",
        "λ",
        "",
        "",
        false,
        "taper",
        r"\lambda",
        "taper ratio",
    ),
    s("tc", "t/c", "", "", false, "t/c", r"t/c", "thickness ratio"),
    s(
        "sref",
        "S",
        "ref",
        "",
        false,
        "Sref",
        r"S_{ref}",
        "reference wing area",
    ),
    s("b", "b", "", "", false, "b", r"b", "wing span"),
    s(
        "cbar",
        "c",
        "",
        "",
        true,
        "cbar",
        r"\bar{c}",
        "mean aerodynamic chord",
    ),
    // Loadings and weights
    s("ws", "W/S", "", "", false, "W/S", r"W/S", "wing loading"),
    s(
        "tw",
        "T/W",
        "",
        "",
        false,
        "T/W",
        r"T/W",
        "thrust-to-weight ratio",
    ),
    s("pw", "P/W", "", "", false, "P/W", r"P/W", "power loading"),
    s("w0", "W", "0", "", false, "W0", r"W_0", "takeoff weight"),
    s("we", "W", "e", "", false, "We", r"W_e", "empty weight"),
    s("wf", "W", "f", "", false, "Wf", r"W_f", "fuel weight"),
    s(
        "wpl",
        "W",
        "pl",
        "",
        false,
        "Wpl",
        r"W_{pl}",
        "payload weight",
    ),
    s("n", "n", "", "", false, "n", r"n", "load factor"),
    // Flight condition
    s("rho", "ρ", "", "", false, "rho", r"\rho", "air density"),
    s(
        "sigma",
        "σ",
        "",
        "",
        false,
        "sigma",
        r"\sigma",
        "density ratio ρ/ρ₀",
    ),
    s(
        "qbar",
        "q",
        "",
        "",
        true,
        "q",
        r"\bar{q}",
        "dynamic pressure",
    ),
    s(
        "mach",
        "M",
        "∞",
        "",
        false,
        "M",
        r"M_\infty",
        "freestream Mach number",
    ),
    s("vs", "V", "s", "", false, "Vs", r"V_s", "stall speed"),
    s("re", "Re", "", "", false, "Re", r"Re", "Reynolds number"),
    s(
        "ps",
        "P",
        "s",
        "",
        false,
        "Ps",
        r"P_s",
        "specific excess power",
    ),
    s(
        "ld",
        "L/D",
        "",
        "",
        false,
        "L/D",
        r"L/D",
        "lift-to-drag ratio",
    ),
    s(
        "ldmax",
        "(L/D)",
        "max",
        "",
        false,
        "(L/D)max",
        r"(L/D)_{\max}",
        "maximum lift-to-drag ratio",
    ),
    // Propulsion
    s(
        "eta_p",
        "η",
        "p",
        "",
        false,
        "eta_p",
        r"\eta_p",
        "propeller efficiency",
    ),
    s(
        "alpha_t",
        "α",
        "",
        "",
        false,
        "alpha",
        r"\alpha",
        "thrust lapse (or angle of attack, by context)",
    ),
    s(
        "tsfc",
        "c",
        "t",
        "",
        false,
        "TSFC",
        r"c_t",
        "thrust-specific fuel consumption",
    ),
    s(
        "beta_w",
        "β",
        "",
        "",
        false,
        "beta",
        r"\beta",
        "weight fraction W/W₀",
    ),
];

pub fn get(id: &str) -> Option<&'static Symbol> {
    SYMBOLS.iter().find(|s| s.id == id)
}

fn sub_char(c: char) -> Option<char> {
    Some(match c {
        '0' => '₀',
        '1' => '₁',
        '2' => '₂',
        '3' => '₃',
        '4' => '₄',
        '5' => '₅',
        '6' => '₆',
        '7' => '₇',
        '8' => '₈',
        '9' => '₉',
        'a' => 'ₐ',
        'e' => 'ₑ',
        'i' => 'ᵢ',
        'j' => 'ⱼ',
        'o' => 'ₒ',
        'p' => 'ₚ',
        'r' => 'ᵣ',
        's' => 'ₛ',
        't' => 'ₜ',
        'u' => 'ᵤ',
        'x' => 'ₓ',
        'β' => 'ᵦ',
        'γ' => 'ᵧ',
        'ρ' => 'ᵨ',
        'φ' => 'ᵩ',
        'χ' => 'ᵪ',
        ',' => ',',
        _ => return None,
    })
}

fn html_escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

impl Symbol {
    /// Unicode text, e.g. `C_D₀` becomes `CD₀`; falls back to `_sub` where a subscript glyph does not exist.
    pub fn unicode(&self) -> String {
        let mut out = String::from(self.base);
        if self.bar {
            out.push('\u{0304}');
        }
        if !self.sub.is_empty() {
            let mapped: Option<String> = self.sub.chars().map(sub_char).collect();
            match mapped {
                Some(m) => out.push_str(&m),
                None => {
                    out.push('_');
                    out.push_str(self.sub);
                }
            }
        }
        if !self.sup.is_empty() {
            out.push('^');
            out.push_str(self.sup);
        }
        out
    }

    /// Plain ASCII for CSV and spreadsheet headers.
    pub fn ascii(&self) -> &'static str {
        self.ascii
    }

    /// LaTeX math-mode source (without `$`).
    pub fn latex(&self) -> &'static str {
        self.latex
    }

    /// HTML with `<sub>`, `<sup>` and a combining bar.
    pub fn html(&self) -> String {
        let mut out = html_escape(self.base);
        if self.bar {
            out.push('\u{0304}');
        }
        if !self.sub.is_empty() {
            out.push_str(&format!("<sub>{}</sub>", html_escape(self.sub)));
        }
        if !self.sup.is_empty() {
            out.push_str(&format!("<sup>{}</sup>", html_escape(self.sup)));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique() {
        for (i, a) in SYMBOLS.iter().enumerate() {
            assert!(
                SYMBOLS[i + 1..].iter().all(|b| b.id != a.id),
                "duplicate {}",
                a.id
            );
        }
    }

    #[test]
    fn renders_every_format() {
        let s = get("cd0").unwrap();
        assert_eq!(s.unicode(), "C_D0");
        assert_eq!(s.latex(), "C_{D_0}");
        assert_eq!(s.html(), "C<sub>D0</sub>");
        assert_eq!(s.ascii(), "CD0");
        assert_eq!(get("cla").unwrap().unicode(), "C_Lα");
        assert_eq!(get("mach").unwrap().html(), "M<sub>∞</sub>");
        assert!(get("qbar").unwrap().unicode().contains('\u{0304}'));
    }
}
