//! End-to-end tests with fake tool executables (unix shell scripts) and golden decks.
#![cfg(unix)]

use acd_tools::jobs::{JobEventKind, JobManager};
use acd_tools::tool::{detect, find_executable, DetectSource};
use acd_tools::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn scratch(tag: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    let p = std::env::temp_dir().join(format!(
        "acd-test-{tag}-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn fake(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

fn model() -> AircraftModel {
    let inp = ModelInputs {
        n_elements: 4,
        sweep_le_deg: 10.0,
        ..Default::default()
    };
    let mut m = AircraftModel::new("Golden", 16.0, 1200.0, &inp).unwrap();
    m.mass_wing = 150.0;
    m
}

fn settings_with(id: ToolId, exe: &Path, work: &Path) -> ToolSettings {
    let mut s = ToolSettings::default();
    s.config_mut(id).path = Some(exe.to_path_buf());
    s.config_mut(id).timeout_s = 20;
    s.work_root = Some(work.to_path_buf());
    s
}

fn golden(name: &str, actual: &str) {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(&p, actual).unwrap();
    }
    let want = std::fs::read_to_string(&p)
        .unwrap_or_else(|_| panic!("missing golden {name}; run with UPDATE_GOLDEN=1"));
    assert_eq!(want, actual, "golden mismatch for {name}");
}

#[test]
fn golden_decks() {
    let m = model();
    let cfg = ToolConfig::default();
    for (id, file, name) in [
        (ToolId::Calculix, "wing.inp", "calculix_wing.inp"),
        (ToolId::Mystran, "wing.dat", "mystran_wing.dat"),
        (ToolId::Aswing, "wing.asw", "aswing_deck.asw"),
        (ToolId::Mbdyn, "wing.mbd", "mbdyn_skeleton.mbd"),
        (ToolId::Dust, "dust.in", "dust_skeleton.in"),
        (
            ToolId::Openvsp,
            "model.vspscript",
            "openvsp_model.vspscript",
        ),
    ] {
        let d = tool_for(id).build_deck(&m, &cfg).unwrap();
        let text = &d.files.iter().find(|(n, _)| n == file).unwrap().1;
        golden(name, text);
    }
}

#[test]
fn detection_paths_and_versions() {
    let dir = scratch("detect");
    let ccx = fake(&dir, "ccx", "echo 'This is Version 2.21'");
    // PATH-like search
    let (src, p) = find_executable(&["ccx"], None, std::slice::from_ref(&dir));
    assert_eq!(src, DetectSource::Path);
    assert_eq!(p.unwrap(), ccx);
    // configured file and configured directory
    assert_eq!(
        find_executable(&["ccx"], Some(&ccx), &[]).0,
        DetectSource::Configured
    );
    assert_eq!(
        find_executable(&["ccx"], Some(&dir), &[]).0,
        DetectSource::Configured
    );
    // configured but wrong: no silent fallback
    assert_eq!(
        find_executable(
            &["ccx"],
            Some(&dir.join("nope")),
            std::slice::from_ref(&dir)
        )
        .0,
        DetectSource::NotFound
    );
    // non-executable file is not detected
    std::fs::write(dir.join("mbdyn"), "x").unwrap();
    assert!(
        find_executable(&["mbdyn"], None, std::slice::from_ref(&dir))
            .1
            .is_none()
    );
    // version probe
    let cfg = ToolConfig {
        path: Some(ccx),
        ..Default::default()
    };
    let d = detect(&*tool_for(ToolId::Calculix), &cfg, &[], true);
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("This is Version 2.21"));
    let none = detect(
        &*tool_for(ToolId::Mystran),
        &ToolConfig::default(),
        &[],
        true,
    );
    assert!(!none.found && none.version.is_none());
}

const CCX_DAT: &str = "echo started
cat > \"$1.dat\" <<'EOF'

 displacements (vx,vy,vz) for set NALL and time  0.1000000E+01

         1  0.000000E+00  0.000000E+00  0.000000E+00
         5  1.000000E-03  2.000000E-03  1.250000E-01

 stresses (elem, integ.pnt.,sxx,syy,szz,sxy,sxz,syz) for set EALL and time  0.1000000E+01

      1   1  1.500000E+08  0.0  0.0  0.0  0.0  0.0
EOF
echo finished";

#[test]
fn calculix_end_to_end() {
    let dir = scratch("ccx");
    let exe = fake(
        &dir,
        "ccx",
        &format!("if [ \"$1\" = \"-v\" ]; then echo v; exit 0; fi\n{CCX_DAT}"),
    );
    let s = settings_with(ToolId::Calculix, &exe, &dir);
    let mut logs = vec![];
    let r = run_blocking(
        ToolId::Calculix,
        &model(),
        &s,
        &AtomicBool::new(false),
        |e| {
            if let RunEvent::Log(_, l) = e {
                logs.push(l)
            }
        },
    )
    .unwrap();
    assert_eq!(logs, vec!["started", "finished"]);
    assert_eq!(r.tip_deflection_m, Some(0.125));
    assert_eq!(r.max_von_mises_pa, Some(1.5e8));
    assert!(r.workdir.join("wing.inp").exists());
    assert!(r.workdir.starts_with(&dir));
}

#[test]
fn every_run_records_what_was_executed() {
    let dir = scratch("provenance");
    let exe = fake(
        &dir,
        "ccx",
        &format!("if [ \"$1\" = \"-v\" ]; then echo 'fake ccx 9'; exit 0; fi\n{CCX_DAT}"),
    );
    let s = settings_with(ToolId::Calculix, &exe, &dir);
    let mut m = model();
    m.run_id = Some("0123456789ab".into());
    let run = || run_blocking(ToolId::Calculix, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let (a, b) = (run(), run());
    let (pa, pb) = (a.provenance.unwrap(), b.provenance.unwrap());
    assert_eq!(pa.inputs, pb.inputs);
    assert!(!pa.inputs.is_empty() && pa.inputs.iter().all(|f| f.sha256.len() == 64));
    assert_eq!(pa.executable, exe);
    assert_eq!(pa.executable_sha256.as_ref().unwrap().len(), 64);
    assert_eq!(pa.version.as_deref(), Some("fake ccx 9"));
    assert_eq!(pa.avides_run_id.as_deref(), Some("0123456789ab"));
    assert_eq!(pa.steps[0].argv[0], exe.display().to_string());
    assert!(pa.steps[0].argv.len() > 1);
    assert_eq!(pa.steps[0].exit_code, Some(0));
    assert!(pa.finished_utc.is_some());
    let saved: acd_tools::Provenance = serde_json::from_str(
        &std::fs::read_to_string(a.workdir.join(acd_tools::provenance::FILE_NAME)).unwrap(),
    )
    .unwrap();
    assert_eq!(saved, pa);
}

#[test]
fn a_failed_run_still_leaves_its_record() {
    let dir = scratch("provfail");
    let exe = fake(&dir, "ccx", "exit 7");
    let s = settings_with(ToolId::Calculix, &exe, &dir);
    let mut work = None;
    let r = run_blocking(
        ToolId::Calculix,
        &model(),
        &s,
        &AtomicBool::new(false),
        |e| {
            if let RunEvent::Workdir(d) = e {
                work = Some(d)
            }
        },
    );
    assert!(r.is_err());
    let text =
        std::fs::read_to_string(work.unwrap().join(acd_tools::provenance::FILE_NAME)).unwrap();
    let p: acd_tools::Provenance = serde_json::from_str(&text).unwrap();
    assert_eq!(p.steps[0].exit_code, Some(7));
}

#[test]
fn mystran_end_to_end() {
    let dir = scratch("mys");
    let exe = fake(
        &dir,
        "mystran",
        "test -f \"$1\" || exit 3\ncat > wing.F06 <<'EOF'\n   D I S P L A C E M E N T S\n\n   1  G  0 0 0 0 0 0\n   5  G  0.0 0.0 4.0E-02 0.0 0.0 0.0\nEOF",
    );
    let s = settings_with(ToolId::Mystran, &exe, &dir);
    let r = run_blocking(
        ToolId::Mystran,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(r.tip_deflection_m, Some(0.04));
}

#[test]
fn mbdyn_with_template_and_scan() {
    let dir = scratch("mbd");
    let tpl = dir.join("tpl.mbd");
    std::fs::write(&tpl, "# span {{span}}\nbegin: data;\nend: data;\n").unwrap();
    let exe = fake(&dir, "mbdyn", "[ \"$1\" = \"-f\" ] || exit 2\ngrep -q 'span 11.3' \"$2\" || exit 4\nprintf '1 0 0 0\\n2 0 5 0.1\\n2 0 5 0.35\\n' > wing.mov\necho 'Peak load factor: 2.5'");
    let mut s = settings_with(ToolId::Mbdyn, &exe, &dir);
    s.mbdyn.template = Some(tpl);
    s.mbdyn.scan = vec![ScanRule {
        name: "peak_n".into(),
        after: "load factor:".into(),
    }];
    let r = run_blocking(ToolId::Mbdyn, &model(), &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert!((r.tip_deflection_m.unwrap() - 0.25).abs() < 1e-12);
    assert_eq!(r.extra["peak_n"], 2.5);
}

#[test]
fn aswing_stdin_commands_and_typed_scan() {
    let dir = scratch("asw");
    let tpl = dir.join("t.asw");
    std::fs::write(&tpl, "Name\n {{name}}\nEnd\n").unwrap();
    let exe = fake(
        &dir,
        "aswing",
        "[ -f \"$1\" ] || exit 2\nn=$(wc -l)\necho \"commands read: $n\"\necho 'CLtot = 0.512'",
    );
    let mut s = settings_with(ToolId::Aswing, &exe, &dir);
    // incomplete by default
    let e = run_blocking(
        ToolId::Aswing,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ToolError::TemplateIncomplete(..)));
    s.aswing.template = Some(tpl);
    s.aswing.commands = vec!["OPER".into(), "QUIT".into()];
    s.aswing.scan = vec![
        ScanRule {
            name: "cl".into(),
            after: "CLtot".into(),
        },
        ScanRule {
            name: "commands".into(),
            after: "commands read:".into(),
        },
    ];
    let r = run_blocking(
        ToolId::Aswing,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(r.cl, Some(0.512));
    assert_eq!(r.extra["commands"], 2.0);
}

#[test]
fn dust_two_step_with_template_dir() {
    let dir = scratch("dust");
    let tpl = dir.join("tpl");
    std::fs::create_dir_all(&tpl).unwrap();
    std::fs::write(tpl.join("dust_pre.in"), "geometry = geo.in\n").unwrap();
    std::fs::write(tpl.join("dust.in"), "uinf = {{speed}}\n").unwrap();
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    fake(&bin, "dust_pre", "test \"$1\" = dust_pre.in || exit 2\nmkdir -p Output\necho pre > Output/geo.h5\necho pre-done");
    let exe = fake(&bin, "dust", "test \"$1\" = dust.in || exit 2\ntest -f Output/geo.h5 || exit 5\ngrep -q 'uinf = 60' dust.in || exit 6\necho r > Output/res_0001.h5\necho dust-done");
    let mut s = settings_with(ToolId::Dust, &exe, &dir);
    s.dust.template = Some(tpl);
    let r = run_blocking(ToolId::Dust, &model(), &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(r.artifacts.len(), 2);
    assert!(r.log_tail.contains(&"dust-done".to_string()));
}

#[test]
fn failures_are_reported() {
    let dir = scratch("fail");
    let exe = fake(&dir, "ccx", "echo boom >&2\nexit 7");
    let mut s = settings_with(ToolId::Calculix, &exe, &dir);
    match run_blocking(
        ToolId::Calculix,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    ) {
        Err(ToolError::ExitStatus {
            code: Some(7),
            tail,
            ..
        }) => assert!(tail.contains("boom")),
        o => panic!("{o:?}"),
    }
    s.calculix.enabled = false;
    assert!(matches!(
        run_blocking(
            ToolId::Calculix,
            &model(),
            &s,
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(ToolError::Disabled(_))
    ));
    let missing = ToolSettings {
        mystran: ToolConfig {
            path: Some(dir.join("zzz")),
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(matches!(
        run_blocking(
            ToolId::Mystran,
            &model(),
            &missing,
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(ToolError::NotFound(_))
    ));
    // exits 0 but writes nothing: parse error
    let quiet = fake(&dir, "mystran", "true");
    let s2 = settings_with(ToolId::Mystran, &quiet, &dir);
    assert!(matches!(
        run_blocking(
            ToolId::Mystran,
            &model(),
            &s2,
            &AtomicBool::new(false),
            |_| {}
        ),
        Err(ToolError::Parse { .. })
    ));
}

#[test]
fn timeout_kills_the_process() {
    let dir = scratch("to");
    let exe = fake(&dir, "ccx", "echo hello\nexec sleep 30");
    let mut s = settings_with(ToolId::Calculix, &exe, &dir);
    s.calculix.timeout_s = 1;
    let t = Instant::now();
    let e = run_blocking(
        ToolId::Calculix,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(e, ToolError::Timeout(ToolId::Calculix, 1)),
        "{e:?}"
    );
    assert!(t.elapsed() < Duration::from_secs(5));
}

#[test]
fn concurrent_jobs_and_cancel() {
    let dir = scratch("conc");
    let slow_ccx = fake(&dir, "ccx", &format!("sleep 1\n{CCX_DAT}"));
    let slow_mys = fake(
        &dir,
        "mystran",
        "sleep 1\ncat > wing.F06 <<'EOF'\n D I S P L A C E M E N T S\n 1 G 0 0 1.0E-01 0 0 0\nEOF",
    );
    let hang = fake(&dir, "mbdyn", "echo up\nexec sleep 60");
    let mut s = ToolSettings {
        work_root: Some(dir.clone()),
        ..Default::default()
    };
    s.calculix.path = Some(slow_ccx);
    s.mystran.path = Some(slow_mys);
    s.mbdyn.path = Some(hang);
    s.mbdyn.template = Some({
        let p = dir.join("t.mbd");
        std::fs::write(&p, "begin: data;\nend: data;\n").unwrap();
        p
    });
    let (tx, rx) = mpsc::channel();
    let mgr = JobManager::new();
    let t = Instant::now();
    let mut handles = vec![];
    for _ in 0..3 {
        handles.push(mgr.submit(ToolId::Calculix, model(), s.clone(), tx.clone()));
        handles.push(mgr.submit(ToolId::Mystran, model(), s.clone(), tx.clone()));
    }
    let hung = mgr.submit(ToolId::Mbdyn, model(), s.clone(), tx.clone());
    drop(tx);
    // wait for the hung job's first log line then cancel it
    let mut finished = 0;
    let mut cancelled = false;
    let mut ok = 0;
    let mut cancel_seen = false;
    while let Ok(ev) = rx.recv_timeout(Duration::from_secs(20)) {
        match ev.kind {
            JobEventKind::Log(_, l) if ev.job == hung.id && l == "up" && !cancelled => {
                hung.cancel();
                cancelled = true;
            }
            JobEventKind::Finished(r) => {
                finished += 1;
                match *r {
                    Ok(_) => ok += 1,
                    Err(ToolError::Cancelled(_)) => cancel_seen = true,
                    Err(e) => panic!("{e}"),
                }
            }
            _ => {}
        }
        if finished == 7 {
            break;
        }
    }
    assert_eq!((finished, ok, cancel_seen), (7, 6, true));
    // six 1-second jobs ran in parallel, not serially
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    for h in handles {
        h.join();
    }
}

#[test]
fn settings_from_project_toml_and_model_from_solution() {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/fighter.toml"),
    )
    .unwrap();
    let none = ToolSettings::from_project_toml(&text).unwrap();
    assert_eq!(none, ToolSettings::default());
    let with = format!("{text}\n[tools]\nkeep_workdirs = true\n[tools.calculix]\npath = \"/opt/ccx\"\ntimeout_s = 42\n[tools.inputs]\naspect_ratio = 6.0\n");
    let s = ToolSettings::from_project_toml(&with).unwrap();
    assert_eq!(s.calculix.timeout_s, 42);
    // A project file never chooses the program to run: its `path` is dropped and reported.
    assert!(s.calculix.path.is_none());
    assert_eq!(
        ToolSettings::executable_overrides(&with),
        vec!["[tools.calculix] path = \"/opt/ccx\"".to_string()]
    );
    assert!(s.calculix.enabled && s.keep_workdirs);
    assert_eq!(s.inputs.aspect_ratio, 6.0);
    let again = ToolSettings::from_project_toml(&s.to_toml().unwrap()).unwrap();
    assert_eq!(again, s);
    let p = acd_core::Project::from_toml(&with).unwrap();
    let sol = acd_core::solve(&p);
    let m = AircraftModel::from_solution(&p.name, &sol, &s.inputs).unwrap();
    assert!((m.span * m.span / m.area - 6.0).abs() < 1e-9);
    assert!(m.mass_wing > 0.0 && m.mass_total > m.mass_wing);
    assert!(ToolSettings::from_project_toml("[tools]\nbogus = [").is_err());
}

#[test]
fn su2_end_to_end_with_fake_gmsh_and_solver() {
    let dir = scratch("su2");
    let gmsh = fake(&dir, "gmsh", "echo meshing; echo fake > wing.su2");
    // The fake solver derives alpha from its config name and writes a history in SU2's CSV
    // layout: CL = 0.1 alpha + 0.05, CD = 0.008 + 0.045 CL^2.
    let exe = fake(
        &dir,
        "SU2_CFD",
        r#"a=$(sed -n 's/^AOA= //p' "$1")
tag=$(sed -n 's/^CONV_FILENAME= //p' "$1")
test -f wing.su2 || { echo no mesh; exit 3; }
awk -v a="$a" 'BEGIN{cl=0.1*a+0.05; cd=0.008+0.045*cl*cl;
 print "\"Inner_Iter\",\"rms[Rho]\",\"CL\",\"CD\",\"CMy\"";
 print "0,-1.0,0.0,0.1,0.0"; printf "1,-8.0,%.8f,%.8f,-0.02\n", cl, cd}' > "$tag.csv""#,
    );
    let mut s = settings_with(ToolId::Su2, &exe, &dir);
    s.su2.helper_path = Some(gmsh);
    s.cfd.alphas_deg = vec![-2.0, 0.0, 2.0, 4.0];
    let r = run_blocking(ToolId::Su2, &model(), &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert!((r.extra["k1"] - 0.045).abs() < 1e-6, "{:?}", r.extra);
    assert!((r.extra["cd0_pressure"] - 0.008).abs() < 1e-6);
    assert!((r.extra["cl_alpha_per_deg"] - 0.1).abs() < 1e-6);
    assert!(r.extra["cd0"] > r.extra["cd0_pressure"]);
    assert!(r.extra["oswald_e"] > 0.0);
    assert!(r.cl.is_some() && r.cd.is_some());
}

#[test]
fn openfoam_end_to_end_with_fake_programs() {
    let dir = scratch("openfoam");
    let gmsh = fake(&dir, "gmsh", "echo meshing; echo fake > wing.msh");
    // gmshToFoam and createPatch are siblings of the solver; they only record that they ran.
    fake(
        &dir,
        "gmshToFoam",
        "test -f \"$3\" || { echo no mesh; exit 3; }; mkdir -p \"$2/constant\"; echo ok > \"$2/constant/converted\"",
    );
    fake(
        &dir,
        "createPatch",
        "test -f \"$2/constant/converted\" || exit 4",
    );
    // The fake solver takes alpha from dragDir in controlDict and writes a forceCoeffs file in
    // the ESI layout (tab separated, columns by name): CL = 0.1 alpha + 0.05, CD = 0.01 + 0.06 CL^2.
    let exe = fake(
        &dir,
        "simpleFoam",
        r##"case="$2"
test -f "$case/constant/converted" || { echo no mesh; exit 3; }
test -f "$case/0/U" && test -f "$case/system/fvSolution" || { echo no case; exit 5; }
echo "Build  : OPENFOAM=2512 patch=0"
echo "    patch wingWall y+ : min = 31.5, max = 190.5, average = 80.25"
mkdir -p "$case/postProcessing/forceCoeffs1/0"
sed -n 's/^ *dragDir *(\(.*\));/\1/p' "$case/system/controlDict" | awk '{a=atan2($3,$1)*180/3.14159265358979;
 cl=0.1*a+0.05; cd=0.01+0.06*cl*cl;
 print "# Force and moment coefficients"; print "#";
 print "# Time\tCd\tCd(f)\tCd(r)\tCl\tCl(f)\tCl(r)\tCmPitch";
 printf "1\t0.5\t0\t0\t0.5\t0\t0\t0\n";
 printf "2\t%.8f\t0\t0\t%.8f\t0\t0\t-0.03\n", cd, cl}' > "$case/postProcessing/forceCoeffs1/0/coefficient.dat""##,
    );
    let mut s = settings_with(ToolId::Openfoam, &exe, &dir);
    s.openfoam.helper_path = Some(gmsh);
    s.cfd.alphas_deg = vec![-2.0, 0.0, 2.0, 4.0];
    s.cfd.iterations = 50;
    let r = run_blocking(
        ToolId::Openfoam,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert!((r.extra["k1"] - 0.06).abs() < 1e-6, "{:?}", r.extra);
    assert!((r.extra["cd0"] - 0.01).abs() < 1e-6);
    assert!((r.extra["cl_alpha_per_deg"] - 0.1).abs() < 1e-6);
    assert!((r.extra["cmy_a0p00"] + 0.03).abs() < 1e-9);
    assert!((r.extra["y_plus_avg"] - 80.25).abs() < 1e-9);
    assert!(r.cl.is_some() && r.cd.is_some() && r.extra["oswald_e"] > 0.0);
    let all = r.notes.join("\n");
    assert!(
        all.contains("SCREENING ONLY") && all.contains("NO boundary layer"),
        "{all}"
    );
    assert!(all.contains("OpenFOAM version v2512"), "{all}");
}

#[test]
fn openfoam_missing_force_coeffs_is_a_clear_error() {
    let dir = scratch("openfoamnofc");
    let gmsh = fake(&dir, "gmsh", "echo fake > wing.msh");
    fake(&dir, "gmshToFoam", "exit 0");
    fake(&dir, "createPatch", "exit 0");
    let exe = fake(&dir, "simpleFoam", "exit 0");
    let mut s = settings_with(ToolId::Openfoam, &exe, &dir);
    s.openfoam.helper_path = Some(gmsh);
    let e = run_blocking(
        ToolId::Openfoam,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err()
    .to_string();
    assert!(e.contains("forceCoeffs"), "{e}");
}

#[test]
fn su2_missing_mesher_is_a_clear_error() {
    let dir = scratch("su2nomesh");
    let exe = fake(&dir, "SU2_CFD", "exit 0");
    let mut s = settings_with(ToolId::Su2, &exe, &dir);
    s.su2.helper_path = Some(dir.join("no-such-gmsh"));
    let e = run_blocking(ToolId::Su2, &model(), &s, &AtomicBool::new(false), |_| {})
        .unwrap_err()
        .to_string();
    assert!(e.contains("gmsh") && e.contains("helper_path"), "{e}");
}

#[test]
fn su2_doe_runs_every_point_and_fits_a_surrogate() {
    let dir = scratch("su2doe");
    let gmsh = fake(&dir, "gmsh", "echo fake > wing.su2");
    // CL = 0.1 alpha + 0.05 and CD = 0.008 + 0.045 CL^2 for every geometry: a constant k1 surface.
    let exe = fake(
        &dir,
        "SU2_CFD",
        r#"a=$(sed -n 's/^AOA= //p' "$1")
tag=$(sed -n 's/^CONV_FILENAME= //p' "$1")
awk -v a="$a" 'BEGIN{cl=0.1*a+0.05; cd=0.008+0.045*cl*cl;
 print "\"Inner_Iter\",\"rms[Rho]\",\"CL\",\"CD\"";
 printf "1,-8.0,%.8f,%.8f\n", cl, cd}' > "$tag.csv""#,
    );
    let mut s = settings_with(ToolId::Su2, &exe, &dir);
    s.su2.helper_path = Some(gmsh);
    s.cfd.alphas_deg = vec![-2.0, 0.0, 2.0, 4.0];
    let out = acd_tools::doe::run_su2_doe(
        &model(),
        &s,
        [6.0, 0.0, 0.08],
        [12.0, 30.0, 0.14],
        12,
        1,
        &AtomicBool::new(false),
        |_, _, _| {},
    )
    .unwrap();
    assert_eq!(out.points.len(), 12);
    assert!(out.skipped.is_empty());
    let (cd0, k1) = out.surrogate.eval(&[9.0, 15.0, 0.11]);
    // cd0 is the Euler value plus the estimated skin friction (a smooth function of geometry)
    assert!(cd0 > 0.008 && cd0 < 0.03, "{cd0}");
    assert!((k1 - 0.045).abs() < 1e-6);
    // too few points is refused before anything runs
    assert!(acd_tools::doe::run_su2_doe(
        &model(),
        &s,
        [6.0, 0.0, 0.08],
        [12.0, 30.0, 0.14],
        5,
        1,
        &AtomicBool::new(false),
        |_, _, _| {}
    )
    .is_err());
}

#[test]
fn openvsp_end_to_end_with_fake_vspscript() {
    let dir = scratch("openvsp");
    // The fake program checks its arguments and the script, then prints what the real script
    // would print and writes the exports.
    let exe = fake(
        &dir,
        "vspscript",
        r#"test "$1" = "-script" || { echo bad args; exit 2; }
grep -q ComputeCompGeom "$2" || { echo no compgeom; exit 3; }
echo "ACD_WETTED ACD_Wing_Surf0 30.0"
echo "ACD_WETTED ACD_HTail_Surf0 5.0"
echo "ACD_WETTED ACD_Fuselage 15.0"
echo "ACD_VOLUME ACD_Fuselage 2.0"
echo fake > model.stp; echo fake > model.stl; echo fake > model.vsp3"#,
    );
    let s = settings_with(ToolId::Openvsp, &exe, &dir);
    let m = model();
    let r = run_blocking(ToolId::Openvsp, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(r.extra["wetted_area_wing_m2"], 30.0);
    assert_eq!(r.extra["wetted_area_total_m2"], 50.0);
    assert!((r.extra["wetted_area_ratio"] - 50.0 / m.area).abs() < 1e-12);
    assert!(r.artifacts.iter().any(|p| p.ends_with("model.stp")));
}

#[test]
fn openvsp_failed_script_is_reported() {
    let dir = scratch("openvspfail");
    let exe = fake(&dir, "vspscript", "echo nothing useful");
    let s = settings_with(ToolId::Openvsp, &exe, &dir);
    let e = run_blocking(
        ToolId::Openvsp,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("ACD_WETTED"), "{e}");
}

fn aviary_model() -> AircraftModel {
    let mut m = model();
    m.mass_total = 70_000.0;
    m.area = 120.0;
    m.mission = Some(acd_tools::model::MissionSummary {
        empty_mass_kg: 38_000.0,
        thrust_n: Some(240_000.0),
        range_m: Some(2_500.0 * 1852.0),
        cruise_altitude_m: Some(10_668.0),
        cruise_mach: Some(0.78),
        cruise_time_s: Some(5.5 * 3600.0),
        fuel_mass_kg: 16_000.0,
        payload_mass_kg: 15_000.0,
        propeller: false,
        cruise_ld: None,
        power_w: None,
    });
    m
}

/// Flow test with a stand-in interpreter (a shell script): checks detection by `import aviary`,
/// the deck files, the step and the parsing of `aviary_results.json`. It does NOT run Aviary;
/// `real_tools.rs::aviary_real_run` does when Aviary is installed.
#[test]
fn aviary_flow_with_fake_python() {
    let dir = scratch("aviary");
    let py = fake(
        &dir,
        "python3",
        r#"if [ "$1" = "-c" ]; then
  case "$2" in "import aviary") exit 0;; *) echo "aviary 9.9.9"; exit 0;; esac
fi
test "$1" = run_aviary.py || exit 2
test -f aviary_overrides.csv || exit 3
echo '{"aviary_version":"9.9.9","converged":true,"gross_mass_kg":77000.0,"operating_mass_kg":44000.0,"fuel_burn_kg":15000.0,"block_time_min":380.0,"range_nmi":2500.0}' > aviary_results.json"#,
    );
    let s = settings_with(ToolId::Aviary, &py, &dir);
    let d = detect(
        &*tool_for(ToolId::Aviary),
        s.config(ToolId::Aviary),
        &[],
        true,
    );
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("aviary 9.9.9"));
    let r = run_blocking(
        ToolId::Aviary,
        &aviary_model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap();
    assert_eq!(r.extra["aviary_gross_mass_kg"], 77_000.0);
    assert_eq!(r.extra["avides_gross_mass_kg"], 70_000.0);
    let csv = std::fs::read_to_string(r.workdir.join("aviary_comparison.csv")).unwrap();
    assert!(csv.contains("Gross weight,kg,70000.000,77000.000,7000.000,10.00,true,"));
    assert!(r
        .artifacts
        .iter()
        .any(|a| a.ends_with("aviary_comparison.csv")));
}

/// Flow test of the RCAIDE hook with a stand-in interpreter (a shell script): detection by
/// `import RCAIDE`, the deck files and the parsing of `rcaide_results.json`. It does NOT run
/// RCAIDE; `real_tools.rs::rcaide_real_run` does when RCAIDE is installed.
#[test]
fn rcaide_flow_with_fake_python() {
    let dir = scratch("rcaide");
    let py = fake(
        &dir,
        "python3",
        r#"if [ "$1" = "-c" ]; then
  case "$2" in "import RCAIDE") exit 0;; *) echo "RCAIDE 9.9.9"; exit 0;; esac
fi
test "$3" = rcaide_run.py || exit 2
test -f rcaide_case.json || exit 3
grep -q '"mtow_kg": 70000.0' rcaide_case.json || exit 4
echo '{"rcaide_version":"9.9.9","weight_method":"FLOPS","converged":false,"operating_empty_kg":46000.0,"fuel_burn_kg":14000.0,"fuel_available_kg":9000.0,"range_nmi":2500.0,"block_time_min":350.0,"cruise_ld_mean":17.5}' > rcaide_results.json"#,
    );
    let s = settings_with(ToolId::Rcaide, &py, &dir);
    let d = detect(
        &*tool_for(ToolId::Rcaide),
        s.config(ToolId::Rcaide),
        &[],
        true,
    );
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("RCAIDE 9.9.9"));
    let mut m = aviary_model();
    m.mission.as_mut().unwrap().cruise_ld = Some(16.0);
    let r = run_blocking(ToolId::Rcaide, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(r.extra["rcaide_empty_mass_kg"], 46_000.0);
    assert_eq!(r.extra["avides_empty_mass_kg"], 38_000.0);
    assert_eq!(r.extra["rcaide_cruise_ld"], 17.5);
    let csv = std::fs::read_to_string(r.workdir.join("rcaide_comparison.csv")).unwrap();
    assert!(csv.contains("Empty weight,kg,38000.000,46000.000,8000.000,21.05,false,"));
    // the fuel room is less than the fuel burned and the run did not converge: both are said
    assert!(r.notes.iter().any(|n| n.contains("did NOT converge")));
    assert!(r.notes.iter().any(|n| n.contains("does not close")));
    let table = acd_tools::tools::rcaide::table_text(&r);
    assert!(table.contains("Cruise L/D"), "{table}");
}

/// A propeller project is refused before anything runs.
#[test]
fn rcaide_refuses_propeller_projects() {
    let mut m = aviary_model();
    m.mission.as_mut().unwrap().propeller = true;
    let e = acd_tools::tool_for(ToolId::Rcaide)
        .build_deck(&m, &Default::default())
        .unwrap_err();
    assert!(e.to_string().contains("turbofan"), "{e}");
}

/// Propeller project: the deck is the turboprop one (shipped freighter overrides and the IPOPT
/// script) and `aviary_results.json` with an optimizer name is parsed. A stand-in interpreter,
/// so this does NOT run Aviary; `real_tools.rs::aviary_prop_real_run` does when it is installed.
#[test]
fn aviary_propeller_flow_with_fake_python() {
    let dir = scratch("aviary-prop");
    let py = fake(
        &dir,
        "python3",
        r#"if [ "$1" = "-c" ]; then
  case "$2" in "import aviary") exit 0;; *) echo "aviary 9.9.9"; exit 0;; esac
fi
test "$1" = run_aviary.py || exit 2
grep -q large_turboprop_freighter aviary_overrides.csv || exit 3
grep -q TurbopropModel run_aviary.py || exit 4
grep -q "aircraft:engine:gearbox:shaft_power_design,160.9" aviary_overrides.csv || exit 5
echo '{"aviary_version":"9.9.9","optimizer":"IPOPT","converged":false,"gross_mass_kg":1500.0,"operating_mass_kg":900.0,"fuel_burn_kg":110.0,"block_time_min":150.0,"range_nmi":300.0}' > aviary_results.json"#,
    );
    let s = settings_with(ToolId::Aviary, &py, &dir);
    // the light-single propeller of the CCBlade example: 2 blades, 1.93 m, 2400 rpm, 120 kW
    let ps = ToolSettings::from_project_toml(CCBLADE_EXAMPLE).unwrap();
    let mut m = aviary_model();
    m.attach_propeller(&ps).unwrap();
    let design_w = m.propeller.as_ref().unwrap().points[0].avides.power_w;
    {
        let ms = m.mission.as_mut().unwrap();
        ms.propeller = true;
        ms.thrust_n = None;
        ms.power_w = Some(2.0 * design_w);
    }
    let r = run_blocking(ToolId::Aviary, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(r.extra["aviary_gross_mass_kg"], 1_500.0);
    assert!(
        r.notes
            .iter()
            .any(|n| n.contains("large_turboprop_freighter") && n.contains("IPOPT")),
        "{:?}",
        r.notes
    );
    // a run that did not converge says so, with the numbers marked as the last iterate
    assert!(r.notes.iter().any(|n| n.contains("did NOT converge")));
    let csv = std::fs::read_to_string(r.workdir.join("aviary_comparison.csv")).unwrap();
    assert!(csv.contains(",false,"), "{csv}");
}

#[test]
fn aviary_missing_import_is_not_found() {
    let dir = scratch("aviary-missing");
    let py = fake(&dir, "python3", "exit 1");
    let s = settings_with(ToolId::Aviary, &py, &dir);
    let d = detect(
        &*tool_for(ToolId::Aviary),
        s.config(ToolId::Aviary),
        &[],
        true,
    );
    assert!(!d.found);
    let e = run_blocking(
        ToolId::Aviary,
        &aviary_model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ToolError::NotFound(ToolId::Aviary)));
}

/// Flow test with a stand-in interpreter: detection by `import pyNastran`, the deck files (the
/// MYSTRAN deck plus the script), the step and the parsing of `pynastran_report.json`. It does
/// NOT run pyNastran; `real_tools.rs::pynastran_real_run` does when it is installed.
#[test]
fn pynastran_flow_with_fake_python() {
    let dir = scratch("pynastran");
    let m = model();
    let ne = m.stations().len() - 1;
    let lift: f64 = m.nodal_lift().iter().skip(1).sum();
    let json = format!(
        r#"{{"pynastran_version":"9.9.9","sol":101,"card_counts":{{"GRID":{},"CBAR":{ne},"PBAR":{ne},"MAT1":1,"SPC1":1,"FORCE":{ne}}},"n_nodes":{},"n_elements":{ne},"n_properties":{ne},"n_materials":1,"n_force_cards":{ne},"force_sum_z_n":{lift},"spc_components":["123456"],"y_min_m":0.0,"y_max_m":{},"cross_reference_ok":true,"cross_reference_error":"","warnings":["warning: fake"],"rewrite":{{"file":"pynastran_rewrite_8.bdf","field_width":8,"reread_card_counts_equal":true,"bytes":10}}}}"#,
        ne + 1,
        ne + 1,
        m.span / 2.0
    );
    let py = fake(
        &dir,
        "python3",
        &format!(
            r#"if [ "$1" = "-c" ]; then
  case "$2" in "import pyNastran.bdf.bdf") exit 0;; *) echo "pyNastran 9.9.9"; exit 0;; esac
fi
test "$1" = pynastran_check.py || exit 2
test "$2" = wing.dat || exit 3
grep -q "^GRID," wing.dat || exit 4
echo '{json}' > pynastran_report.json
echo x > pynastran_rewrite_8.bdf"#
        ),
    );
    let s = settings_with(ToolId::Pynastran, &py, &dir);
    let d = detect(
        &*tool_for(ToolId::Pynastran),
        s.config(ToolId::Pynastran),
        &[],
        true,
    );
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("pyNastran 9.9.9"));
    let r = run_blocking(ToolId::Pynastran, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert_eq!(r.extra["cards_grid"], (ne + 1) as f64);
    // the fake reported one warning, so exactly that check fails
    assert_eq!(r.extra["checks_failed"], 1.0);
    assert!(r
        .notes
        .iter()
        .any(|n| n.starts_with("FAILED reader warnings")));
    let csv = std::fs::read_to_string(r.workdir.join("pynastran_report.csv")).unwrap();
    assert!(csv.contains(&format!("GRID,{},{},true", ne + 1, ne + 1)));
    assert!(csv.contains("reader warnings,0,1,false"));
    assert!(r.workdir.join("wing.dat").exists());
}

#[test]
fn pynastran_missing_import_is_not_found() {
    let dir = scratch("pynastran-missing");
    let py = fake(&dir, "python3", "exit 1");
    let s = settings_with(ToolId::Pynastran, &py, &dir);
    let e = run_blocking(
        ToolId::Pynastran,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ToolError::NotFound(ToolId::Pynastran)));
}

/// Code_Aster is template only: found by name, but the run is refused until the user has
/// replaced every `__FILL__`.
#[test]
fn code_aster_is_template_only_and_refused() {
    let dir = scratch("aster");
    let exe = fake(&dir, "run_aster", "exit 0");
    let s = settings_with(ToolId::CodeAster, &exe, &dir);
    let d = detect(
        &*tool_for(ToolId::CodeAster),
        s.config(ToolId::CodeAster),
        &[],
        false,
    );
    assert!(d.found);
    assert_eq!(d.verification, acd_tools::tool::Verification::TemplateOnly);
    let e = run_blocking(
        ToolId::CodeAster,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(
        matches!(e, ToolError::TemplateIncomplete(ToolId::CodeAster, _)),
        "{e}"
    );
    let deck = tool_for(ToolId::CodeAster)
        .build_deck(&model(), s.config(ToolId::CodeAster))
        .unwrap();
    assert_eq!(deck.files[0].0, "wing.comm");
    assert!(deck.files[0].1.contains("MECA_STATIQUE"));
}

const CCBLADE_EXAMPLE: &str = include_str!("../../../examples/class_light_ccblade.toml");

fn ccblade_model() -> (AircraftModel, ToolSettings) {
    let s = ToolSettings::from_project_toml(CCBLADE_EXAMPLE).unwrap();
    let mut m = model();
    m.attach_propeller(&s).unwrap();
    (m, s)
}

/// The propeller case holds what `acd_prop` computes: same thrust and power, one polar table per
/// station on a symmetric angle grid (the script mirrors it), the design point first.
#[test]
fn ccblade_case_is_the_acd_prop_solution() {
    let (m, _) = ccblade_model();
    let c = m.propeller.as_ref().unwrap();
    let names: Vec<_> = c.points.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["design", "static", "takeoff", "climb"]);
    assert_eq!((c.n_blades, c.polar_kind.as_str()), (2, "parametric"));
    assert!((c.radius_m - 0.965).abs() < 1e-9);
    let d = &c.points[0];
    assert!(
        (d.avides.power_w - 120_000.0).abs() < 600.0,
        "{:?}",
        d.avides
    );
    assert_eq!(d.stations.len(), 40);
    assert!(c.alpha_deg.windows(2).all(|w| w[1] > w[0]));
    for (a, b) in c.alpha_deg.iter().zip(c.alpha_deg.iter().rev()) {
        assert!((a + b).abs() < 1e-12);
    }
    let st = &d.stations[10];
    assert_eq!(st.cl.len(), 3);
    assert_eq!(st.cl[0].len(), c.alpha_deg.len());
    // the table is the AVIDES polar: zero lift near the zero-lift angle of the default polar
    let k = c.alpha_deg.iter().position(|a| *a == -3.0).unwrap();
    assert!(st.cl[1][k].abs() < 1e-6, "{}", st.cl[1][k]);
}

#[test]
fn ccblade_needs_a_propeller_table() {
    let mut m = model();
    let e = m.attach_propeller(&ToolSettings::default()).unwrap_err();
    assert!(e.to_string().contains("[tools.propeller]"), "{e}");
    let e = tool_for(ToolId::Ccblade)
        .build_deck(&m, &ToolConfig::default())
        .unwrap_err();
    assert!(e.to_string().contains("propeller"), "{e}");
}

/// Flow test with a stand-in interpreter: detection by `import wisdem.ccblade.ccblade`, the deck
/// files, the step and the parsing of `ccblade_results.json` into the comparison table. It does
/// NOT run CCBlade; `real_tools.rs::ccblade_real_run` does when it is installed.
#[test]
fn ccblade_flow_with_fake_python() {
    let dir = scratch("ccblade");
    let (m, mut s) = ccblade_model();
    let c = m.propeller.as_ref().unwrap();
    // a fake CCBlade that returns exactly +5 percent thrust, torque and power at every point
    let pts: Vec<String> = c
        .points
        .iter()
        .map(|p| {
            format!(
                r#"{{"name":"{}","evaluated_speed_ms":{},"thrust_n":{},"torque_nm":{},"power_w":{}}}"#,
                p.name,
                p.speed_ms.max(0.5),
                p.avides.thrust_n * 1.05,
                p.avides.torque_nm * 1.05,
                p.avides.power_w * 1.05
            )
        })
        .collect();
    let json = format!(
        r#"{{"ccblade_version":"9.9.9","points":[{}]}}"#,
        pts.join(",")
    );
    let py = fake(
        &dir,
        "python3",
        &format!(
            r#"if [ "$1" = "-c" ]; then
  case "$2" in "import wisdem.ccblade.ccblade") exit 0;; *) exit 5;; esac
fi
if [ "$1" = "-W" ] && [ "$2" = "ignore" ] && [ "$3" = "-c" ]; then echo "wisdem 9.9.9 (CCBlade)"; exit 0; fi
test "$1" = "-W" || exit 2
test "$3" = ccblade_run.py || exit 3
grep -q '"alpha_deg"' ccblade_case.json || exit 4
echo '{json}' > ccblade_results.json"#
        ),
    );
    s.ccblade.path = Some(py.clone());
    s.ccblade.timeout_s = 20;
    s.work_root = Some(dir.clone());
    let d = detect(
        &*tool_for(ToolId::Ccblade),
        s.config(ToolId::Ccblade),
        &[],
        true,
    );
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("wisdem 9.9.9 (CCBlade)"));
    let r = run_blocking(ToolId::Ccblade, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    let a = r.extra["avides_design_thrust_n"];
    assert!((r.extra["ccblade_design_thrust_n"] / a - 1.05).abs() < 1e-9);
    assert!((a - c.points[0].avides.thrust_n).abs() < 1e-9);
    // Ct follows from the thrust with the AVIDES definition, so it moves by the same 5 percent
    assert!((r.extra["ccblade_climb_ct"] / r.extra["avides_climb_ct"] - 1.05).abs() < 1e-9);
    // efficiency is T V / P: unchanged when thrust and power both scale
    assert!((r.extra["ccblade_takeoff_eta"] - r.extra["avides_takeoff_eta"]).abs() < 1e-9);
    // no efficiency row for the static point, and a note that it ran at 0.5 m/s
    assert!(!r.extra.contains_key("ccblade_static_eta"));
    assert!(r
        .notes
        .iter()
        .any(|n| n.contains("point 'static'") && n.contains("0.5 m/s")));
    let csv = std::fs::read_to_string(r.workdir.join("ccblade_comparison.csv")).unwrap();
    assert!(csv.starts_with(
        "point,speed_m_s,rpm,quantity,unit,avides,ccblade,difference,difference_percent\n"
    ));
    assert!(csv.contains(",Thrust,N,"));
    assert!(csv.contains(",5.00\n"));
    let t = acd_tools::tools::ccblade::table_text(&r, m.propeller.as_ref().unwrap());
    assert!(
        t.contains("AVIDES") && t.contains("CCBlade") && t.contains("+5.0"),
        "{t}"
    );
    let pts = acd_tools::tools::ccblade::comparison_points(&r);
    assert_eq!(pts.len(), m.propeller.as_ref().unwrap().points.len());
    assert!(pts.windows(2).all(|w| w[0].speed_ms <= w[1].speed_ms));
    assert!(pts[0].rows.iter().any(|x| x.0 == "Thrust" && x.4.is_some()));
    assert!(r.workdir.join("ccblade_case.json").exists());
    assert!(r.workdir.join("ccblade_run.py").exists());
}

#[test]
fn ccblade_missing_import_is_not_found() {
    let dir = scratch("ccblade-missing");
    let py = fake(&dir, "python3", "exit 1");
    let (m, mut s) = ccblade_model();
    s.ccblade.path = Some(py);
    s.work_root = Some(dir);
    let e = run_blocking(ToolId::Ccblade, &m, &s, &AtomicBool::new(false), |_| {}).unwrap_err();
    assert!(matches!(e, ToolError::NotFound(ToolId::Ccblade)));
}

/// QBlade is GPL and runs as its own program: found by name, never run.
#[test]
fn qblade_is_detection_only() {
    let dir = scratch("qblade");
    let exe = fake(&dir, "QBlade", "exit 0");
    let s = settings_with(ToolId::Qblade, &exe, &dir);
    let d = detect(
        &*tool_for(ToolId::Qblade),
        s.config(ToolId::Qblade),
        &[],
        false,
    );
    assert!(d.found);
    let e = run_blocking(
        ToolId::Qblade,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("detection only"), "{e}");
}

fn tigl_model() -> AircraftModel {
    use acd_tools::tools::tigl::{BodyRef, GeometryCase, SurfaceRef};
    let mut m = model();
    m.geometry = Some(GeometryCase {
        cpacs_xml: "<cpacs/>".into(),
        surfaces: vec![
            SurfaceRef {
                name: "Wing".into(),
                symmetric: true,
                true_area: false,
                area_m2: 20.0,
                span_m: 12.0,
            },
            SurfaceRef {
                name: "Vertical tail".into(),
                symmetric: false,
                true_area: true,
                area_m2: 2.0,
                span_m: 2.0,
            },
        ],
        bodies: vec![BodyRef {
            name: "Fuselage".into(),
            length_m: 10.0,
            volume_m3: 12.0,
        }],
    });
    m
}

#[test]
fn tigl_needs_the_cpacs_case() {
    let e = tool_for(ToolId::Tigl)
        .build_deck(&model(), &ToolConfig::default())
        .unwrap_err();
    assert!(e.to_string().contains("CPACS"), "{e}");
}

#[test]
fn tigl_deck_has_cpacs_script_and_area_planes() {
    let d = tool_for(ToolId::Tigl)
        .build_deck(&tigl_model(), &ToolConfig::default())
        .unwrap();
    let names: Vec<_> = d.files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(
        names,
        ["airframe.cpacs.xml", "tigl_case.json", "tigl_run.py"]
    );
    let plan: serde_json::Value = serde_json::from_str(&d.files[1].1).unwrap();
    // wing: projected on the x-y plane (1); fin: true planform area (0)
    assert_eq!(plan["surfaces"][0]["area_plane"], 1);
    assert_eq!(plan["surfaces"][1]["area_plane"], 0);
    assert!(d.files[2].1.contains("ApplySymmetries"));
}

/// Flow test with a stand-in interpreter: detection by importing `tigl3` and `tixi3`, the deck
/// files, the step and the parsing of `tigl_results.json` into the comparison. It does NOT run
/// TiGL; `crates/acd-oml/tests/tigl_real.rs` does when it is installed.
#[test]
fn tigl_flow_with_fake_python() {
    let dir = scratch("tigl");
    let m = tigl_model();
    let mut s = ToolSettings::default();
    // one-sided TiGL values of a symmetric wing (doubled by the parser), a fin, a fuselage
    let json = r#"{"tigl_version":"9.9.9","tigl_library":"9.9.9-rc","tixi_version":"8.8.8","bounding_box_m":[0,-6,-1,10,6,3],"wings":[{"uid":"Wing","symmetry":2,"reference_area_m2":10.5,"wetted_area_m2":21.0,"volume_m3":1.5,"span_m":12.0},{"uid":"Vertical_tail","symmetry":0,"reference_area_m2":2.0,"wetted_area_m2":4.0,"volume_m3":0.2,"span_m":2.0}],"fuselages":[{"uid":"Fuselage","length_m":10.1,"surface_area_m2":30.0,"volume_m3":12.6}],"step_file":"tigl_oml.step","iges_file":"tigl_oml.igs"}"#;
    let py = fake(
        &dir,
        "python3",
        &format!(
            r#"if [ "$1" = "-c" ]; then
  case "$2" in "import tigl3.tigl3wrapper, tixi3.tixi3wrapper") exit 0;; *) exit 5;; esac
fi
if [ "$1" = "-W" ] && [ "$2" = "ignore" ] && [ "$3" = "-c" ]; then echo "TiGL 9.9.9, TiXI 8.8.8"; exit 0; fi
test "$1" = "-W" || exit 2
test "$3" = tigl_run.py || exit 3
grep -q cpacs tigl_case.json || exit 4
echo step > tigl_oml.step; echo iges > tigl_oml.igs
echo '{json}' > tigl_results.json"#
        ),
    );
    s.tigl.path = Some(py);
    s.tigl.timeout_s = 20;
    s.work_root = Some(dir.clone());
    let d = detect(&*tool_for(ToolId::Tigl), s.config(ToolId::Tigl), &[], true);
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("TiGL 9.9.9, TiXI 8.8.8"));
    let r = run_blocking(ToolId::Tigl, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    // symmetric wing: 2 x 10.5 = 21 m2 against 20 m2 AVIDES (+5 percent)
    assert!((r.extra["tigl_wing_area_m2"] - 21.0).abs() < 1e-9);
    assert!((r.extra["avides_wing_area_m2"] - 20.0).abs() < 1e-9);
    assert!((r.extra["tigl_wing_wetted_area_m2"] - 42.0).abs() < 1e-9);
    // no AVIDES wetted area or wing volume exists, so nothing is claimed for it
    assert!(!r.extra.contains_key("avides_wing_wetted_area_m2"));
    assert!((r.extra["tigl_vertical_tail_area_m2"] - 2.0).abs() < 1e-9);
    assert!((r.extra["tigl_fuselage_volume_m3"] - 12.6).abs() < 1e-9);
    let csv = std::fs::read_to_string(r.workdir.join("tigl_comparison.csv")).unwrap();
    assert!(csv.starts_with("entity,quantity,unit,avides,tigl,difference,difference_percent\n"));
    assert!(csv.contains("Wing,Planform area,m2,20.000000,21.000000,1.000000,5.00\n"));
    assert!(csv.contains("Wing,Wetted area,m2,,42.000000,,\n"));
    let t = acd_tools::tools::tigl::table_text(&r);
    assert!(t.contains("TiGL") && t.contains("+5.00"), "{t}");
    assert!(r.workdir.join("airframe.cpacs.xml").exists());
    assert!(r.workdir.join("tigl_oml.step").exists());
    assert!(r.artifacts.iter().any(|a| a.ends_with("tigl_oml.igs")));
    assert!(r.notes.iter().any(|n| n.contains("Apache-2.0")));
    assert!(r.notes.iter().any(|n| n.contains("bounding box")));
}

#[test]
fn tigl_empty_export_is_an_error() {
    let dir = scratch("tigl-empty");
    let json = r#"{"tigl_version":"1","tigl_library":"1","tixi_version":"1","bounding_box_m":[],"wings":[],"fuselages":[],"step_file":"tigl_oml.step","iges_file":"tigl_oml.igs"}"#;
    let py = fake(
        &dir,
        "python3",
        &format!(
            r#"if [ "$1" = "-c" ]; then exit 0; fi
echo '{json}' > tigl_results.json"#
        ),
    );
    let mut s = ToolSettings::default();
    s.tigl.path = Some(py);
    s.work_root = Some(dir);
    let e = run_blocking(
        ToolId::Tigl,
        &tigl_model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(e.to_string().contains("tigl_oml.step"), "{e}");
}

#[test]
fn tigl_missing_import_is_not_found() {
    let dir = scratch("tigl-missing");
    let py = fake(&dir, "python3", "exit 1");
    let mut s = ToolSettings::default();
    s.tigl.path = Some(py);
    s.work_root = Some(dir);
    let e = run_blocking(
        ToolId::Tigl,
        &tigl_model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ToolError::NotFound(ToolId::Tigl)));
}

fn cad_model() -> AircraftModel {
    use acd_tools::tools::cadquery::{CadBody, CadCase, CadStation, CadSurface};
    let mut m = model();
    m.cad = Some(CadCase {
        surfaces: vec![CadSurface {
            name: "Wing".into(),
            symmetric: true,
            vertical: false,
            cant: false,
            area_m2: 20.0,
            span_m: 12.0,
            lofts: vec![vec![vec![[0.0, 0.0, 0.0]; 3]]],
        }],
        bodies: vec![CadBody {
            name: "Fuselage".into(),
            y: 0.0,
            symmetric: false,
            length_m: 10.0,
            volume_m3: 12.0,
            stations: vec![CadStation {
                x: 0.0,
                width: 1.0,
                height: 1.0,
                zc: 0.0,
                n: 2.0,
            }],
        }],
        extents_m: [10.0, 12.0, 2.0],
    });
    m
}

#[test]
fn cadquery_needs_the_section_case() {
    let e = tool_for(ToolId::Cadquery)
        .build_deck(&model(), &ToolConfig::default())
        .unwrap_err();
    assert!(e.to_string().contains("sections"), "{e}");
}

#[test]
fn cadquery_deck_has_case_and_script() {
    let d = tool_for(ToolId::Cadquery)
        .build_deck(&cad_model(), &ToolConfig::default())
        .unwrap();
    let names: Vec<_> = d.files.iter().map(|f| f.0.as_str()).collect();
    assert_eq!(names, ["cadquery_case.json", "cadquery_run.py"]);
    let case: serde_json::Value = serde_json::from_str(&d.files[0].1).unwrap();
    assert_eq!(case["surfaces"][0]["name"], "Wing");
    assert_eq!(case["ring_points"], 48);
    assert!(d.files[1].1.contains("makeLoft") && d.files[1].1.contains("importStep"));
}

/// Flow test with a stand-in interpreter: detection by importing `cadquery`, the deck files, the
/// step and the parsing of `cadquery_results.json` into the comparison (and a TiGL reference
/// found next to the work directory). It does NOT run CadQuery;
/// `crates/acd-oml/tests/cadquery_real.rs` does when it is installed.
#[test]
fn cadquery_flow_with_fake_python() {
    let dir = scratch("cadquery");
    let m = cad_model();
    // a TiGL run of the same airframe (AVIDES numbers equal) and one of another airframe
    let t = dir.join("acd-tigl-1-2-0");
    std::fs::create_dir_all(&t).unwrap();
    std::fs::write(
        t.join("tigl_comparison.csv"),
        "entity,quantity,unit,avides,tigl,difference,difference_percent\nWing,Planform area,m2,20.000000,20.100000,0.1,0.5\nWing,Volume,m3,,3.0,,\nFuselage,Volume,m3,12.0,12.1,0.1,0.8\n",
    )
    .unwrap();
    let mut s = ToolSettings::default();
    let json = r#"{"cadquery_version":"9.9.9","ocp_version":"7.7.7","components":[{"name":"Wing","kind":"surface","valid":true,"solids":1,"volume_m3":3.3,"area_m2":40.0,"bbox_m":[0,-6,0,2,6,1],"planform_area_m2":20.2,"span_m":12.0},{"name":"Fuselage","kind":"body","valid":true,"solids":1,"volume_m3":12.12,"area_m2":30.0,"bbox_m":[0,-1,-1,10,1,1],"length_m":10.0,"loft":"ruled"}],"component_volume_sum_m3":15.42,"union":{"valid":true,"solids":1,"volume_m3":15.0,"area_m2":60.0,"bbox_m":[0,-6,-1,10,6,1]},"union_single_valid_solid":true,"step_file":"cadquery_oml.step","stl_file":"cadquery_oml.stl","parts_step_file":"cadquery_parts.step","step_reopened":{"valid":true,"solids":1,"volume_m3":15.0,"area_m2":60.0,"bbox_m":[0,-6,-1,10,6,1]},"step_holds":"union solid"}"#;
    let py = fake(
        &dir,
        "python3",
        &format!(
            r#"if [ "$1" = "-c" ]; then
  case "$2" in "import cadquery") exit 0;; *) exit 5;; esac
fi
if [ "$1" = "-W" ] && [ "$2" = "ignore" ] && [ "$3" = "-c" ]; then echo "CadQuery 9.9.9, OCP 7.7.7"; exit 0; fi
test "$1" = "-W" || exit 2
test "$3" = cadquery_run.py || exit 3
grep -q Wing cadquery_case.json || exit 4
echo step > cadquery_oml.step; echo stl > cadquery_oml.stl; echo parts > cadquery_parts.step
echo '{json}' > cadquery_results.json"#
        ),
    );
    s.cadquery.path = Some(py);
    s.cadquery.timeout_s = 20;
    s.work_root = Some(dir.clone());
    let d = detect(
        &*tool_for(ToolId::Cadquery),
        s.config(ToolId::Cadquery),
        &[],
        true,
    );
    assert!(d.found);
    assert_eq!(d.version.as_deref(), Some("CadQuery 9.9.9, OCP 7.7.7"));
    let r = run_blocking(ToolId::Cadquery, &m, &s, &AtomicBool::new(false), |_| {}).unwrap();
    assert!((r.extra["cadquery_wing_area_m2"] - 20.2).abs() < 1e-9);
    assert!((r.extra["avides_wing_area_m2"] - 20.0).abs() < 1e-9);
    assert!((r.extra["cadquery_fuselage_volume_m3"] - 12.12).abs() < 1e-9);
    assert!((r.extra["cadquery_union_volume_m3"] - 15.0).abs() < 1e-9);
    assert_eq!(r.extra["union_single_valid_solid"], 1.0);
    // the bounding box is compared with the extents of the sections
    assert!((r.extra["avides_union_bbox_span_m"] - 12.0).abs() < 1e-9);
    // no AVIDES wing volume exists, so nothing is claimed for it
    assert!(!r.extra.contains_key("avides_wing_volume_m3"));
    let csv = std::fs::read_to_string(r.workdir.join("cadquery_comparison.csv")).unwrap();
    assert!(csv.starts_with(
        "entity,quantity,unit,avides,cadquery,difference,difference_percent,tigl,tigl_vs_cadquery_percent\n"
    ));
    // 20.2 against AVIDES 20.0 is +1 percent, against TiGL 20.1 it is +0.50 percent
    assert!(
        csv.contains("Wing,Planform area,m2,20.000000,20.200000,0.200000,1.00,20.100000,0.50\n"),
        "{csv}"
    );
    assert!(
        csv.contains("Wing,Volume,m3,,3.300000,,,3.000000,10.00\n"),
        "{csv}"
    );
    let t = acd_tools::tools::cadquery::table_text(&r);
    assert!(
        t.contains("CadQuery") && t.contains("TiGL") && t.contains("+1.00"),
        "{t}"
    );
    assert!(r.workdir.join("cadquery_oml.step").exists());
    assert!(r.artifacts.iter().any(|a| a.ends_with("cadquery_oml.stl")));
    assert!(r.notes.iter().any(|n| n.contains("Apache-2.0")));
    assert!(r.notes.iter().any(|n| n.contains("one valid solid")));
    assert!(r.notes.iter().any(|n| n.contains("lofted ruled")));
}

#[test]
fn cadquery_ignores_a_tigl_run_of_another_airframe() {
    let dir = scratch("cadquery-other");
    let t = dir.join("acd-tigl-1-2-0");
    std::fs::create_dir_all(&t).unwrap();
    std::fs::write(
        t.join("tigl_comparison.csv"),
        "entity,quantity,unit,avides,tigl,difference,difference_percent\nWing,Planform area,m2,23.1,23.1,0,0\n",
    )
    .unwrap();
    let work = dir.join("acd-cadquery-1-2-0");
    std::fs::create_dir_all(&work).unwrap();
    let c = cad_model().cad.unwrap();
    assert!(acd_tools::tools::cadquery::find_tigl_reference(&work, &c).is_none());
}

#[test]
fn cadquery_missing_import_is_not_found() {
    let dir = scratch("cadquery-missing");
    let py = fake(&dir, "python3", "exit 1");
    let mut s = ToolSettings::default();
    s.cadquery.path = Some(py);
    s.work_root = Some(dir);
    let e = run_blocking(
        ToolId::Cadquery,
        &cad_model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(e, ToolError::NotFound(ToolId::Cadquery)));
}

#[test]
fn flowunsteady_detects_julia_and_refuses_the_template() {
    let dir = scratch("flowu");
    let julia = fake(
        &dir,
        "julia",
        "echo 'Julia 1.10.4, FLOWUnsteady 3.4.0'; echo done > ran.marker",
    );
    let d = detect(
        &*tool_for(ToolId::Flowunsteady),
        &ToolConfig {
            path: Some(julia.clone()),
            ..Default::default()
        },
        &[],
        true,
    );
    assert!(d.found);
    assert_eq!(
        d.version.as_deref(),
        Some("Julia 1.10.4, FLOWUnsteady 3.4.0")
    );
    assert_eq!(d.verification, Verification::TemplateOnly);
    // a run is refused: the skeleton has __FILL__ markers, and julia is never started on it
    let mut m = model();
    m.flowunsteady = Some(acd_tools::tools::flowunsteady::FlowuCase {
        wing_span_m: 12.0,
        wing_area_m2: 16.0,
        root_chord_m: 1.6,
        tip_chord_m: 1.0,
        rotors: vec![acd_tools::tools::flowunsteady::FlowuRotor {
            name: "r".into(),
            radius_m: 1.0,
            blades: 3,
            spanpos: 0.5,
            xpos: -0.5,
            zpos: 0.0,
            rpm: None,
            tip_speed_ms: None,
        }],
        ..Default::default()
    });
    let work = scratch("flowu-work");
    let s = settings_with(ToolId::Flowunsteady, &julia, &work);
    let e = run_blocking(
        ToolId::Flowunsteady,
        &m,
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(matches!(
        e,
        ToolError::TemplateIncomplete(ToolId::Flowunsteady, _)
    ));
    // and without a case there is no deck at all
    let e = run_blocking(
        ToolId::Flowunsteady,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| {},
    )
    .unwrap_err();
    assert!(
        e.to_string().contains("needs the wing and its rotors"),
        "{e}"
    );
}

#[test]
fn project_settings_that_change_what_runs_wait_for_consent() {
    let dir = std::env::temp_dir().join(format!("acd-trust-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let template = dir.join("beam.comm");
    std::fs::write(&template, "one").unwrap();
    let text = format!(
        "[tools.openvsp]\nextra_args = [\"-x\"]\n[tools.code_aster]\ntemplate = '{}'\n",
        template.display()
    );
    let mut s = ToolSettings::from_project_toml(&text).unwrap();
    assert!(s.blocked(ToolId::Openvsp).is_some());
    assert!(s.blocked(ToolId::Su2).is_none());
    let err = run_blocking(
        ToolId::Openvsp,
        &model(),
        &s,
        &AtomicBool::new(false),
        |_| panic!("nothing may start"),
    )
    .unwrap_err();
    assert!(matches!(err, ToolError::Untrusted { .. }), "{err}");

    let accepted = s.blocked(ToolId::CodeAster).unwrap().fingerprint();
    s.trusted.push(accepted);
    assert!(s.blocked(ToolId::CodeAster).is_none());
    // Editing the template asks again.
    std::fs::write(&template, "two").unwrap();
    assert!(s.blocked(ToolId::CodeAster).is_some());
    std::fs::remove_dir_all(&dir).unwrap();
}
