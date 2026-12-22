//! The `lattice` command line. The commands run in the library, so this binary and the Python package give the same
//! output and exit code for each command.

use std::io;
use std::process::ExitCode;

/// Records are many small values, which the system allocator on Windows handles slowly.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    let stdout = io::stdout();
    let stderr = io::stderr();
    let mut stdout = stdout.lock();
    let mut stderr = stderr.lock();
    let code = lattice_ontology::cli::run_with(std::env::args_os(), &mut stdout, &mut stderr);
    ExitCode::from(code)
}
