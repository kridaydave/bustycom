//! `busty-asm`: the persistent assembler helper.
//!
//! Spawned once per build by `bustc` (the `llvm` feature, `BUSTY_ASM_HELPER`), it
//! holds LLVM in its own process and lowers modules the parent sends over stdin,
//! one framed request at a time. Keeping LLVM here rather than in `bustc` is the
//! point: the parent's resident set and LLVM's context stay in two processes, so a
//! whole-build `ru_maxrss` is their max, not their sum (BUST-134), while the
//! per-module `llc` spawn the subprocess backend paid is still gone.
//!
//! A request frame carries the module text; a reply carries the object
//! (`status 0`) or a UTF-8 error (`status 1`). The helper exits on EOF, which is
//! the parent closing its stdin at the end of the build.

#[cfg(feature = "llvm")]
fn main() {
    use std::io::{Read, Write};

    let args: Vec<String> = std::env::args().skip(1).collect();
    let (triple, opt_level) = match busty_codegen::helper::parse_args(args) {
        Ok(parts) => parts,
        Err(reason) => {
            eprintln!("busty-asm: {reason}");
            std::process::exit(2);
        }
    };
    let assembler = match busty_codegen::inprocess::Assembler::new(&triple, opt_level) {
        Ok(assembler) => assembler,
        Err(reason) => {
            eprintln!("busty-asm: could not start LLVM: {reason}");
            std::process::exit(1);
        }
    };

    let stdin = std::io::stdin();
    let stdout = std::io::stdout();
    let mut input = stdin.lock();
    let mut output = stdout.lock();

    loop {
        match busty_codegen::helper::read_frame(&mut input) {
            Ok((_status, module)) => {
                let module = String::from_utf8_lossy(&module);
                let reply = match assembler.assemble(&module) {
                    Ok(object) => (0u8, object),
                    Err(reason) => (1u8, reason.into_bytes()),
                };
                if busty_codegen::helper::write_frame(&mut output, reply.0, &reply.1).is_err() {
                    // The parent went away mid-reply; there is no one to read it.
                    break;
                }
            }
            // A clean EOF at a frame boundary is the parent closing the build.
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => {
                eprintln!("busty-asm: {e}");
                std::process::exit(1);
            }
        }
    }
    let _ = output.flush();
}

#[cfg(not(feature = "llvm"))]
fn main() {
    eprintln!("busty-asm: the in-process assembler needs the `llvm` feature (cargo build --features llvm)");
    std::process::exit(2);
}
