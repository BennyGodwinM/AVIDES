//! Central symbol table: one source of truth for engineering notation.
//!
//! Every symbol has a plain key (the ASCII name used in code and tables, such as `CD0`), a small
//! TeX-style markup string (`C_{D_0}`, `C_{L_\alpha}`, `\Lambda_{LE}`) and metadata. Report
//! writers (HTML, PDF, LaTeX, Excel) and the UI all render from the markup, so a symbol is
//! spelled once. The markup subset is: `_x` / `_{...}` subscript, `^x` / `^{...}` superscript,
//! `{...}` groups, `\rm` (upright until the end of the group) and Greek commands (`\alpha` ...).

/// One entry of the symbol table.
#[derive(Clone, Copy, Debug)]
pub struct Symbol {
    /// Plain key used in tables and code.
    pub key: &'static str,
    /// Markup, e.g. `C_{L_\alpha}`.
    pub tex: &'static str,
    pub name: &'static str,
    pub unit: &'static str,
    pub group: &'static str,
}

const fn s(
    key: &'static str,
    tex: &'static str,
    name: &'static str,
    unit: &'static str,
    group: &'static str,
) -> Symbol {
    Symbol {
        key,
        tex,
        name,
        unit,
        group,
    }
}

/// Greek commands: (name, Unicode char, letter of the PDF Symbol font).
pub const GREEK: &[(&str, char, char)] = &[
    ("alpha", 'α', 'a'),
    ("beta", 'β', 'b'),
    ("gamma", 'γ', 'g'),
    ("delta", 'δ', 'd'),
    ("epsilon", 'ε', 'e'),
    ("varepsilon", 'ε', 'e'),
    ("zeta", 'ζ', 'z'),
    ("eta", 'η', 'h'),
    ("theta", 'θ', 'q'),
    ("lambda", 'λ', 'l'),
    ("mu", 'μ', 'm'),
    ("nu", 'ν', 'n'),
    ("pi", 'π', 'p'),
    ("rho", 'ρ', 'r'),
    ("sigma", 'σ', 's'),
    ("tau", 'τ', 't'),
    ("phi", 'φ', 'f'),
    ("chi", 'χ', 'c'),
    ("psi", 'ψ', 'y'),
    ("omega", 'ω', 'w'),
    ("Gamma", 'Γ', 'G'),
    ("Delta", 'Δ', 'D'),
    ("Theta", 'Θ', 'Q'),
    ("Lambda", 'Λ', 'L'),
    ("Pi", 'Π', 'P'),
    ("Sigma", 'Σ', 'S'),
    ("Phi", 'Φ', 'F'),
    ("Psi", 'Ψ', 'Y'),
    ("Omega", 'Ω', 'W'),
    ("infty", '∞', '¥'),
    ("partial", '∂', '¶'),
    ("pm", '±', '±'),
    ("cdot", '·', '·'),
];

pub const SYMBOLS: &[Symbol] = &[
    // Masses and weights
    s("W0", "W_0", "Takeoff weight (mass)", "kg", "Weights"),
    s("We", "W_e", "Empty weight (mass)", "kg", "Weights"),
    s(
        "Wf",
        "W_f",
        "Fuel weight (mass) including reserve",
        "kg",
        "Weights",
    ),
    s(
        "Wp",
        "W_p",
        "Payload and crew weight (mass)",
        "kg",
        "Weights",
    ),
    s("Ww", "W_w", "Wing group weight (mass)", "kg", "Weights"),
    s(
        "Weng",
        "W_{eng}",
        "Engine group weight (mass)",
        "kg",
        "Weights",
    ),
    s(
        "We_eng",
        "W_{eng}",
        "Engine group weight (mass)",
        "kg",
        "Weights",
    ),
    s(
        "Wfix",
        "W_{fix}",
        "Fixed equipment and other empty weight",
        "kg",
        "Weights",
    ),
    s(
        "Wlift",
        "W_{lift}",
        "Lift-system hardware weight",
        "kg",
        "Weights",
    ),
    s("Wf/W0", "W_f/W_0", "Fuel fraction", "-", "Weights"),
    s("We/W0", "W_e/W_0", "Empty weight fraction", "-", "Weights"),
    s("Wp/W0", "W_p/W_0", "Payload fraction", "-", "Weights"),
    s(
        "Wfix/W0",
        "W_{fix}/W_0",
        "Fixed equipment fraction",
        "-",
        "Weights",
    ),
    s(
        "Wend/W0",
        "W_{end}/W_0",
        "Mission end weight fraction",
        "-",
        "Weights",
    ),
    s("We,I", "W_{e,I}", "Class I empty weight", "kg", "Weights"),
    s(
        "We,II",
        "W_{e,II}",
        "Class II empty weight",
        "kg",
        "Weights",
    ),
    s(
        "beta",
        "\\beta",
        "Instantaneous weight fraction W/W_0",
        "-",
        "Weights",
    ),
    s("cw", "c_w", "Wing mass per unit area", "kg/m2", "Weights"),
    // Loadings and geometry
    s("W/S", "W/S", "Wing loading", "N/m2", "Geometry"),
    s(
        "W/S*",
        "(W/S)^*",
        "Optimum wing loading",
        "N/m2",
        "Geometry",
    ),
    s(
        "T/W",
        "T/W",
        "Thrust-to-weight ratio (sea-level static)",
        "-",
        "Propulsion",
    ),
    s(
        "T/W*",
        "(T/W)^*",
        "Optimum thrust loading",
        "-",
        "Propulsion",
    ),
    s("P/W", "P/W", "Power loading", "W/N", "Propulsion"),
    s(
        "T_SL",
        "T_{SL}",
        "Sea-level static thrust",
        "N",
        "Propulsion",
    ),
    s(
        "P_SL",
        "P_{SL}",
        "Sea-level static power",
        "W",
        "Propulsion",
    ),
    s(
        "T_SL/W0",
        "T_{SL}/W_0",
        "Required sea-level static thrust loading",
        "-",
        "Propulsion",
    ),
    s(
        "T/W|inst",
        "(T/W)_{inst}",
        "Instantaneous thrust loading",
        "-",
        "Propulsion",
    ),
    s(
        "alpha",
        "\\alpha",
        "Thrust (power) lapse",
        "-",
        "Propulsion",
    ),
    s("eta", "\\eta_p", "Propeller efficiency", "-", "Propulsion"),
    s(
        "sfc",
        "c",
        "Thrust specific fuel consumption",
        "1/h",
        "Propulsion",
    ),
    s(
        "c",
        "c",
        "Thrust specific fuel consumption",
        "1/h",
        "Propulsion",
    ),
    s(
        "TSFC",
        "c_T",
        "Thrust specific fuel consumption",
        "kg/(N s)",
        "Propulsion",
    ),
    s("S", "S", "Wing reference area", "m2", "Geometry"),
    s("St", "S_t", "Horizontal tail area", "m2", "Geometry"),
    s("Sv", "S_v", "Vertical tail area", "m2", "Geometry"),
    s("b", "b", "Wing span", "m", "Geometry"),
    s("AR", "AR", "Aspect ratio b^2/S", "-", "Geometry"),
    s("lambda", "\\lambda", "Taper ratio", "-", "Geometry"),
    s("c_r", "c_r", "Root chord", "m", "Geometry"),
    s("c_t", "c_t", "Tip chord", "m", "Geometry"),
    s("c_bar", "\\bar c", "Mean chord", "m", "Geometry"),
    s("MAC", "\\bar c", "Mean aerodynamic chord", "m", "Geometry"),
    s(
        "Lambda_c/4",
        "\\Lambda_{c/4}",
        "Quarter-chord sweep",
        "deg",
        "Geometry",
    ),
    s(
        "Lambda_LE",
        "\\Lambda_{LE}",
        "Leading-edge sweep",
        "deg",
        "Geometry",
    ),
    s("Gamma", "\\Gamma", "Dihedral angle", "deg", "Geometry"),
    s("l_f", "l_f", "Fuselage length", "m", "Geometry"),
    s("d_f", "d_f", "Fuselage diameter", "m", "Geometry"),
    s("l/d", "l_f/d_f", "Fuselage fineness ratio", "-", "Geometry"),
    s("lt", "l_t", "Tail arm", "m", "Geometry"),
    s("V_f", "V_f", "Fuel volume", "m3", "Geometry"),
    s("rho_f", "\\rho_f", "Fuel density", "kg/m3", "Geometry"),
    s("Swet/S", "S_{wet}/S", "Wetted area ratio", "-", "Geometry"),
    // Aerodynamics
    s(
        "CD0",
        "C_{D_0}",
        "Zero-lift drag coefficient",
        "-",
        "Aerodynamics",
    ),
    s("CD", "C_D", "Drag coefficient", "-", "Aerodynamics"),
    s("CL", "C_L", "Lift coefficient", "-", "Aerodynamics"),
    s(
        "CDR",
        "C_{D_R}",
        "Additional (store, gear, flap) drag coefficient",
        "-",
        "Aerodynamics",
    ),
    s(
        "CDmin",
        "C_{D_{min}}",
        "Minimum drag coefficient",
        "-",
        "Aerodynamics",
    ),
    s(
        "dCD0,TO",
        "\\Delta C_{D_0,TO}",
        "Takeoff drag increment",
        "-",
        "Aerodynamics",
    ),
    s("K1", "K_1", "Induced drag factor", "-", "Aerodynamics"),
    s("K2", "K_2", "Linear drag term", "-", "Aerodynamics"),
    s(
        "CLmax",
        "C_{L_{max}}",
        "Maximum lift coefficient",
        "-",
        "Aerodynamics",
    ),
    s(
        "CLmax,TO",
        "C_{L_{max,TO}}",
        "Maximum lift coefficient, takeoff",
        "-",
        "Aerodynamics",
    ),
    s(
        "CLmax,L",
        "C_{L_{max,L}}",
        "Maximum lift coefficient, landing",
        "-",
        "Aerodynamics",
    ),
    s(
        "CL*",
        "C_L^*",
        "Lift coefficient at best L/D",
        "-",
        "Aerodynamics",
    ),
    s("L/D", "L/D", "Lift-to-drag ratio", "-", "Aerodynamics"),
    s(
        "(L/D)max",
        "(L/D)_{max}",
        "Maximum lift-to-drag ratio",
        "-",
        "Aerodynamics",
    ),
    s(
        "CLa",
        "C_{L_\\alpha}",
        "Aircraft lift-curve slope",
        "1/rad",
        "Aerodynamics",
    ),
    s(
        "CLa,w",
        "C_{L_{\\alpha,w}}",
        "Wing lift-curve slope",
        "1/rad",
        "Aerodynamics",
    ),
    s(
        "CLa,t",
        "C_{L_{\\alpha,t}}",
        "Tail lift-curve slope",
        "1/rad",
        "Aerodynamics",
    ),
    s(
        "de/da",
        "d\\varepsilon/d\\alpha",
        "Downwash gradient",
        "-",
        "Aerodynamics",
    ),
    s("Re", "Re", "Reynolds number", "-", "Aerodynamics"),
    s(
        "Cf",
        "C_f",
        "Skin friction coefficient",
        "-",
        "Aerodynamics",
    ),
    s("FF", "FF", "Form factor", "-", "Aerodynamics"),
    // Flight conditions
    s("q", "q", "Dynamic pressure", "Pa", "Flight condition"),
    s("n", "n", "Load factor", "-", "Flight condition"),
    s(
        "Ps",
        "P_s",
        "Specific excess power",
        "m/s",
        "Flight condition",
    ),
    s("V", "V", "True airspeed", "m/s", "Flight condition"),
    s("M", "M", "Mach number", "-", "Flight condition"),
    s("a", "a", "Speed of sound", "m/s", "Flight condition"),
    s("h", "h", "Altitude", "m", "Flight condition"),
    s("T", "T", "Static temperature", "K", "Flight condition"),
    s("p", "p", "Static pressure", "Pa", "Flight condition"),
    s("rho", "\\rho", "Air density", "kg/m3", "Flight condition"),
    s(
        "dISA",
        "\\Delta T_{ISA}",
        "Temperature offset from ISA",
        "K",
        "Flight condition",
    ),
    s(
        "theta",
        "\\theta",
        "Temperature ratio T/T_{SL}",
        "-",
        "Flight condition",
    ),
    s(
        "delta",
        "\\delta",
        "Pressure ratio p/p_{SL}",
        "-",
        "Flight condition",
    ),
    s("sigma", "\\sigma", "Density ratio", "-", "Flight condition"),
    s("Vs", "V_s", "Stall speed", "m/s", "Flight condition"),
    s(
        "Vs1",
        "V_{s_1}",
        "Stall speed, clean",
        "m/s",
        "Flight condition",
    ),
    s(
        "Vmax",
        "V_{max}",
        "Maximum level speed",
        "m/s",
        "Flight condition",
    ),
    s("h_serv", "h_{serv}", "Service ceiling", "m", "Performance"),
    s("h_abs", "h_{abs}", "Absolute ceiling", "m", "Performance"),
    // Stability
    s("MAC", "\\bar c", "Mean aerodynamic chord", "m", "Stability"),
    s(
        "Vh",
        "V_H",
        "Horizontal tail volume coefficient",
        "-",
        "Stability",
    ),
    s(
        "Vv",
        "V_V",
        "Vertical tail volume coefficient",
        "-",
        "Stability",
    ),
    s("SM", "SM", "Static margin", "% MAC", "Stability"),
    s("x_np", "x_{np}", "Neutral point", "% MAC", "Stability"),
    s("x_cg", "x_{cg}", "Centre of gravity", "% MAC", "Stability"),
    s(
        "x_cg,aft",
        "x_{cg,aft}",
        "Aft CG limit",
        "% MAC",
        "Stability",
    ),
    s(
        "Cm_alpha",
        "C_{m_\\alpha}",
        "Pitching-moment slope",
        "1/rad",
        "Stability",
    ),
    s(
        "Cn_beta",
        "C_{n_\\beta}",
        "Yaw stiffness",
        "1/rad",
        "Stability",
    ),
    s(
        "Cl_beta",
        "C_{l_\\beta}",
        "Dihedral effect",
        "1/rad",
        "Stability",
    ),
    // Loads
    s(
        "n_req",
        "n_{req}",
        "Highest required load factor",
        "-",
        "Loads",
    ),
    s("n_lim", "n_{lim}", "Limit load factor", "-", "Loads"),
    s(
        "n_neg",
        "n_{neg}",
        "Negative limit load factor",
        "-",
        "Loads",
    ),
    s("n_ult", "n_{ult}", "Ultimate load factor", "-", "Loads"),
    s("n_lim W", "n_{lim}W", "Limit load", "kN", "Loads"),
    s("n_ult W", "n_{ult}W", "Ultimate load", "kN", "Loads"),
    s("VA", "V_A", "Design maneuvering speed", "m/s", "Loads"),
    s("VC", "V_C", "Design cruise speed", "m/s", "Loads"),
    s("VD", "V_D", "Design dive speed", "m/s", "Loads"),
    s(
        "M_root",
        "M_{root}",
        "Limit wing root bending moment",
        "kN m",
        "Loads",
    ),
    s(
        "M_ult",
        "M_{ult}",
        "Ultimate wing root bending moment",
        "kN m",
        "Loads",
    ),
    // Optimisation, cost, statistics
    s("J", "J", "Objective function", "-", "Optimisation"),
    s("J*", "J^*", "Optimum objective", "-", "Optimisation"),
    s("Q", "Q", "Production quantity", "-", "Cost"),
    s("FTA", "N_{FTA}", "Flight test aircraft", "-", "Cost"),
    s("Neng", "N_{eng}", "Engines per aircraft", "-", "Cost"),
    s("Fmat", "F_{mat}", "Material cost factor", "-", "Cost"),
    s("mu", "\\mu", "Mean", "-", "Statistics"),
    s(
        "sigma_sd",
        "\\sigma",
        "Standard deviation",
        "-",
        "Statistics",
    ),
    s("CV", "CV", "Coefficient of variation", "%", "Statistics"),
    s("N", "N", "Sample count", "-", "Statistics"),
    s("P05", "P_{05}", "5th percentile", "-", "Statistics"),
    s("P50", "P_{50}", "Median", "-", "Statistics"),
    s("P95", "P_{95}", "95th percentile", "-", "Statistics"),
    s("R", "R", "Range", "km", "Performance"),
    s("E", "E", "Endurance", "h", "Performance"),
    s("g", "g", "Gravitational acceleration", "m/s2", "Constants"),
];

/// Look up the markup for a plain key.
pub fn tex_of(key: &str) -> Option<&'static str> {
    SYMBOLS.iter().find(|x| x.key == key).map(|x| x.tex)
}

/// One styled run of text produced from markup.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub text: String,
    /// Draw with the Greek (PDF Symbol) font; `text` holds the Symbol-font letter.
    pub greek: bool,
    pub italic: bool,
    /// Font-size multiplier (1 normal, 0.7 script, 0.49 script of script).
    pub scale: f64,
    /// Baseline shift in units of the base font size; positive moves down.
    pub dy: f64,
    /// Unicode form of the run (Greek letters as Greek Unicode).
    pub unicode: String,
}

struct P<'a> {
    c: &'a [char],
    i: usize,
    out: Vec<Run>,
}

impl P<'_> {
    fn push(
        &mut self,
        text: String,
        greek: bool,
        italic: bool,
        scale: f64,
        dy: f64,
        unicode: String,
    ) {
        self.out.push(Run {
            text,
            greek,
            italic,
            scale,
            dy,
            unicode,
        });
    }
    /// Parse until the closing brace (or end), at the given script state.
    fn seq(&mut self, scale: f64, dy: f64, mut upright: bool, grouped: bool) {
        while self.i < self.c.len() {
            let ch = self.c[self.i];
            match ch {
                '}' => {
                    self.i += 1;
                    if grouped {
                        return;
                    }
                }
                '{' => {
                    self.i += 1;
                    self.seq(scale, dy, upright, true);
                }
                '_' | '^' => {
                    self.i += 1;
                    let (s2, d2) = if ch == '_' {
                        (scale * 0.7, dy + 0.22 * scale)
                    } else {
                        (scale * 0.7, dy - 0.38 * scale)
                    };
                    if self.i < self.c.len() && self.c[self.i] == '{' {
                        self.i += 1;
                        self.seq(s2, d2, upright, true);
                    } else {
                        self.atom(s2, d2, upright);
                    }
                }
                '\\' => {
                    self.i += 1;
                    let start = self.i;
                    while self.i < self.c.len() && self.c[self.i].is_ascii_alphabetic() {
                        self.i += 1;
                    }
                    let name: String = self.c[start..self.i].iter().collect();
                    if name == "rm" {
                        upright = true;
                    } else if name == "bar" {
                        // Overbar: rendered as a prefix mark in text outputs.
                        self.push("_".into(), false, false, scale, dy - 0.0, "\u{0304}".into());
                        self.out.pop();
                        self.atom(scale, dy, upright);
                        if let Some(l) = self.out.last_mut() {
                            l.unicode.push('\u{0304}');
                        }
                    } else if let Some((_, u, sym)) = GREEK.iter().find(|g| g.0 == name) {
                        self.push(sym.to_string(), true, false, scale, dy, u.to_string());
                    }
                }
                _ => self.atom(scale, dy, upright),
            }
        }
    }
    /// One character, or one run of letters when upright/multi-letter text follows.
    fn atom(&mut self, scale: f64, dy: f64, upright: bool) {
        if self.i >= self.c.len() {
            return;
        }
        let ch = self.c[self.i];
        if ch == '\\' {
            self.seq_one(scale, dy, upright);
            return;
        }
        if ch == '{' {
            self.i += 1;
            self.seq(scale, dy, upright, true);
            return;
        }
        self.i += 1;
        let mut t = ch.to_string();
        if ch.is_ascii_alphabetic() && !upright {
            // A lone variable letter is italic; a word (two or more letters) is upright.
            while self.i < self.c.len() && self.c[self.i].is_ascii_alphabetic() && scale < 1.0 {
                t.push(self.c[self.i]);
                self.i += 1;
            }
            let italic = t.chars().count() == 1;
            self.push(t.clone(), false, italic, scale, dy, t);
        } else {
            self.push(t.clone(), false, false, scale, dy, t);
        }
    }
    fn seq_one(&mut self, scale: f64, dy: f64, upright: bool) {
        let save = self.c.len();
        let _ = save;
        // Parse a single command by temporarily limiting to one item.
        let before = self.out.len();
        self.i += 0;
        let mut up = upright;
        // Re-enter seq but stop after one command.
        let ch = self.c[self.i];
        if ch == '\\' {
            self.i += 1;
            let start = self.i;
            while self.i < self.c.len() && self.c[self.i].is_ascii_alphabetic() {
                self.i += 1;
            }
            let name: String = self.c[start..self.i].iter().collect();
            if let Some((_, u, sym)) = GREEK.iter().find(|g| g.0 == name) {
                self.push(sym.to_string(), true, false, scale, dy, u.to_string());
            } else if name == "rm" {
                up = true;
            }
        }
        let _ = (before, up);
    }
}

/// Parse markup to styled runs.
pub fn runs(tex: &str) -> Vec<Run> {
    let c: Vec<char> = tex.chars().collect();
    let mut p = P {
        c: &c,
        i: 0,
        out: Vec::new(),
    };
    p.seq(1.0, 0.0, false, false);
    // Base-level letters: lone letters italic, digits and symbols upright, multi-letter words
    // (such as AR, SM, max) upright.
    let mut out: Vec<Run> = Vec::new();
    for mut r in p.out {
        if !r.greek && r.scale >= 1.0 && r.text.chars().all(|c| c.is_ascii_alphabetic()) {
            r.italic = true;
        }
        match out.last_mut() {
            Some(l)
                if !l.greek
                    && !r.greek
                    && l.italic == r.italic
                    && l.scale == r.scale
                    && l.dy == r.dy =>
            {
                l.text.push_str(&r.text);
                l.unicode.push_str(&r.unicode);
            }
            _ => out.push(r),
        }
    }
    // Words of two or more base letters (AR, SM, FF, Re) are upright.
    for r in out.iter_mut() {
        if r.scale >= 1.0
            && r.italic
            && r.text.chars().count() > 1
            && r.text.chars().all(|c| c.is_ascii_alphabetic())
            && r.text.chars().any(|c| c.is_ascii_uppercase())
            && r.text.chars().filter(|c| c.is_ascii_uppercase()).count() == r.text.chars().count()
        {
            r.italic = false;
        }
        if r.scale >= 1.0
            && r.italic
            && matches!(r.text.as_str(), "Re" | "FF" | "AR" | "SM" | "CV" | "MAC")
        {
            r.italic = false;
        }
    }
    out
}

fn sub_char(c: char, sup: bool) -> Option<char> {
    let sub = "₀₁₂₃₄₅₆₇₈₉ₐₑₕᵢⱼₖₗₘₙₒₚᵣₛₜᵤᵥₓ";
    let sub_src = "0123456789aehijklmnoprstuvx";
    let sup_s = "⁰¹²³⁴⁵⁶⁷⁸⁹*";
    let sup_src = "0123456789*";
    if sup {
        sup_src
            .chars()
            .position(|x| x == c)
            .and_then(|i| sup_s.chars().nth(i))
    } else {
        sub_src
            .chars()
            .position(|x| x == c)
            .and_then(|i| sub.chars().nth(i))
    }
}

/// Plain Unicode rendering for Excel and terminals: Greek letters, Unicode sub/superscripts
/// where they exist (otherwise `_x` / `^x`).
pub fn plain(tex: &str) -> String {
    let mut s = String::new();
    for r in runs(tex) {
        if r.scale >= 1.0 {
            s.push_str(&r.unicode);
        } else {
            let sup = r.dy < 0.0;
            let m: Option<String> = r.unicode.chars().map(|c| sub_char(c, sup)).collect();
            match m {
                Some(m) => s.push_str(&m),
                None => {
                    s.push(if sup { '^' } else { '_' });
                    s.push_str(&r.unicode);
                }
            }
        }
    }
    s
}

/// Plain rendering of a string that may contain `$...$` math segments.
pub fn plain_text(s: &str) -> String {
    if !s.contains('$') {
        return s.to_string();
    }
    s.split('$')
        .enumerate()
        .map(|(i, p)| if i % 2 == 1 { plain(p) } else { p.to_string() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscripts_and_greek() {
        assert_eq!(plain("C_{D_0}"), "C_D₀".replace("_D", "_D"));
        assert_eq!(plain("\\Lambda_{LE}"), "Λ_LE");
        assert_eq!(plain("\\eta_p"), "ηₚ");
        let r = runs("C_{L_\\alpha}");
        assert!(r.iter().any(|x| x.greek && x.text == "a"));
        assert_eq!(runs("C_{D_0}").len(), 3);
    }
    #[test]
    fn table_keys_resolve() {
        assert_eq!(tex_of("CD0"), Some("C_{D_0}"));
        assert!(tex_of("nonsense").is_none());
        assert_eq!(plain_text("$\\alpha$ and $K_1$"), "α and K₁");
    }
}
