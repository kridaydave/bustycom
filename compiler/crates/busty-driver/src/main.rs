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
    // Before anything can panic: an aborting binary has no other place to
    // answer rustc's 101 with the buffers flushed.
    busty_driver::install_ice_hook();
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    // Read before the thread is spawned: the answer is needed only if the spawn
    // fails, and a failed spawn is the one host failure that happens before
    // `run` exists to emit a diagnostic of its own.
    let json = busty_driver::wants_json(&args);
    // The worker exits the process itself once `run` answers, flush first:
    // `process::exit` runs no Rust destructors, so the stdio buffers `run`
    // wrote to (a piped `--print` block sits in `print!`'s buffer) would be
    // lost without the flush. Leaving teardown to the main thread's return
    // instead costs real resident pages on every invocation: thread-exit,
    // TLS destructors and the runtime cleanup fault in roughly 1.9 MB of
    // cold std/libc text a one-shot compiler never touches again, which is
    // most of the empty crate's peak over the compile's own high-water mark
    // (measured at the stamps: 2.6 MB at the last phase boundary, 4.6 MB at
    // exit; ~4.5 MB with the exit taken here). A panic in the worker is answered
    // by `install_ice_hook` above, before the abort that `panic = "abort"` ends
    // it with: the hook flushes and exits 101, so the exit status is rustc's ICE
    // one either way and the join below never sees an `Err` (an aborting panic
    // cannot unwind out of the closure). The `Ok(())` arm is therefore
    // unreachable in practice (the worker exits the process or panics out of
    // it); 101 is kept as its answer so the fallback reads the same as the ICE
    // it sits beside.
    let worker: Result<std::thread::JoinHandle<()>, std::io::Error> = std::thread::Builder::new().name("bustc".to_owned()).stack_size(COMPILE_STACK).spawn(move || {
        let status = busty_driver::run(args);
        use std::io::Write;
        let _ = std::io::stdout().flush();
        let _ = std::io::stderr().flush();
        std::process::exit(status.code());
    });
    let code = match worker {
        Ok(handle) => match handle.join() {
            Ok(()) => 101,
            // A panic in the compiler is this compiler's bug, and it exits the way
            // rustc's own ICEs do rather than pretending the program compiled.
            Err(_) => 101,
        },
        // A thread that cannot be spawned is an environment failure, not a refusal:
        // the build did not run. It carries `BUSTY006` like every other host
        // failure, so a build system reading codes sees the machine and not the
        // crate, and exits 2 because no verdict about the program exists.
        Err(e) => {
            let message = format!("could not start the compile: {e}");
            match json {
                true => {
                    let diagnostic = busty_diag::Diagnostic::error(
                        busty_diag::Code::HOST_FAILURE,
                        busty_span::Span::DUMMY,
                        message,
                    );
                    let rendered = busty_diag::render_human(&diagnostic, None);
                    let _ = busty_diag::write_json(&mut std::io::stderr(), &diagnostic, Some(&rendered));
                }
                false => eprintln!("error[BUSTY006]: {message}"),
            }
            2
        }
    };
    ExitCode::from(code as u8)
}
