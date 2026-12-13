//! `acd-pyembed [--engine DIR] [--version]`: reads a bridge request on stdin, prints the result JSON on stdout.
use std::io::Read;
use std::path::PathBuf;

fn main() {
    let mut args = std::env::args().skip(1);
    let mut engine = PathBuf::from("python");
    let mut version = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--engine" => engine = args.next().map(PathBuf::from).unwrap_or(engine),
            "--version" => version = true,
            _ => {}
        }
    }
    let res = if version {
        acd_pyembed::versions()
    } else {
        let mut s = String::new();
        std::io::stdin().read_to_string(&mut s).expect("read stdin");
        acd_pyembed::run_request(&engine, &s)
    };
    match res {
        Ok(s) => println!("{s}"),
        Err(e) => {
            println!("{}", serde_json::json!({ "error": e }));
            std::process::exit(2);
        }
    }
}
