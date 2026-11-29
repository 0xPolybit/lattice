//! The `lattice` command line. The commands run in the library, so this binary and the Python package give the same
//! output and exit code for each command.

use std::io;
use std::process::ExitCode;

fn main() -> ExitCode {
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut stdout = stdout.lock();
    let mut stderr = stderr.lock();
    let code = lattice_ontology::cli::run_with(std::env::args_os(), &mut stdout, &mut stderr);
    ExitCode::from(code)
}
