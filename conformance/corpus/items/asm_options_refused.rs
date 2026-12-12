// kind = "refuse"
// stdout = "100000000\n"
// exit = 0
// code = "BUSTY002"
//
// `asm!` with `options(…)`: rustc reads the options as promises about the block
// (no stack, no flags, no memory), and a comment-only template needs none of them.
// Refused naming `options` rather than the macro, because the next crate's wall
// should say which part of `asm!` this build does not carry.
// ---
use core::arch::asm;

fn main() {
    let mut p: u64 = 100_000_000;
    unsafe {
        asm!("/*{0}*/", inout(reg) p, options(nostack));
    }
    println!("{}", p);
}
