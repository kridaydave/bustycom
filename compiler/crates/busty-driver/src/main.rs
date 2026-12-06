//! `bustyc` — the binary cargo calls when it is told `RUSTC=bustyc`.

use std::process::ExitCode;

fn main() -> ExitCode {
    let status = busty_driver::run(std::env::args_os().skip(1));
    ExitCode::from(status.code() as u8)
}
