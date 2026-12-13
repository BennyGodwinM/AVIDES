use acd_mdo::cli::{run_engine, run_mdo, EngineArgs, MdoArgs};
use clap::{Parser, Subcommand};
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "acd-mdo",
    version,
    about = "AVIDES OpenMDAO optimization and constraint analysis"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Optimize a project file with OpenMDAO.
    Run(MdoArgs),
    /// Show which Python and OpenMDAO will be used.
    Engine(EngineArgs),
}

fn main() -> ExitCode {
    let r = match Cli::parse().cmd {
        Cmd::Run(a) => run_mdo(a),
        Cmd::Engine(a) => run_engine(a),
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
