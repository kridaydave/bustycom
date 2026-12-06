//! The proc-macro host process.
//!
//! rustc's proc-macro ABI is not ours to invent: a proc-macro crate is a dylib
//! linked against the sysroot's `proc_macro`, and expanding it means speaking that
//! bridge's server side. Kriday's ruling is that **a rustc host process is
//! allowed** — the same route rust-analyzer's `proc-macro-srv` and rustdoc take —
//! so this binary is that host, spawned by the driver, and the compiler's own peak
//! is untouched by it.
//!
//! What that costs, said plainly: the host is a second process with its own floor,
//! so a tree peak that includes a proc-macro expansion is *this* compiler's peak,
//! 145.297 MiB at 1M lines, **plus** the host's. It is not free memory; it is
//! memory outside the number the budget is written in, and any claim about a crate
//! that expands proc macros has to say which process it is a claim about.

use std::io::{self, BufRead, Write};

fn main() {
    // v1 speaks a line protocol and refuses every request by name. No expansion
    // is attempted, so no macro is silently dropped.
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    eprintln!("busty-macro-host: loading rustc-ABI dylibs is not implemented in this build");
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let _ = writeln!(stdout, "{{\"error\":\"not-implemented\",\"request\":{line:?}}}");
        let _ = stdout.flush();
    }
}
