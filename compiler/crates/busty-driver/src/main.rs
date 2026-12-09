//! `bustc` — the binary cargo calls when it is told `RUSTC=bustc`.

use std::process::ExitCode;

/// The stack the compile runs on.
///
/// Every pass walks the expression and block trees by recursion, so a source
/// program nested deeply enough overflows the 8 MiB main-thread stack and aborts
/// with exit 134 and no diagnostic — `let z = ((((…1…))));` at 700 levels did
/// exactly that. rustc runs its own work on a thread it sizes for this reason; the
/// depth limits in the front end and the type checker refuse long before this
/// bound, and this is the margin behind them.
const COMPILE_STACK: usize = 64 * 1024 * 1024;

/// The process's allocator, wrapped so a run asked to be measured can be asked
/// how many bytes it is holding at any boundary. Installed here rather than in the
/// library, because a binary can have exactly one global allocator and a profiling
/// build has its own to put underneath (`Counting<dhat::Alloc>`). Disabled, the
/// wrapper is the system allocator plus one relaxed load per allocation.
#[global_allocator]
static ALLOCATOR: busty_driver::accounting::Counting<std::alloc::System> =
    busty_driver::accounting::Counting { inner: std::alloc::System };


fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let worker = std::thread::Builder::new().name("bustc".to_owned()).stack_size(COMPILE_STACK).spawn(move || {
        busty_driver::run(args)
    });
    let code = match worker {
        Ok(handle) => match handle.join() {
            Ok(status) => status.code(),
            // A panic in the compiler is this compiler's bug, and it exits the way
            // rustc's own ICEs do rather than pretending the program compiled.
            Err(_) => 101,
        },
        // A thread that cannot be spawned is an environment failure, not a refusal:
        // the build did not run.
        Err(e) => {
            eprintln!("error: could not start the compile: {e}");
            2
        }
    };
    ExitCode::from(code as u8)
}
