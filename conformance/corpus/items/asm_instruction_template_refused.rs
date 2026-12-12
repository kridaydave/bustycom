// kind = "refuse"
// stdout = "100000000\n"
// exit = 0
// code = "BUSTY002"
//
// A template that holds an instruction: `nop` is machine code this backend does
// not emit, and lowering it as the comment-only barrier would be a program that
// prints rustc's answer while doing nothing rustc did. Refused with the template
// quoted, so the wall says which instruction it met.
// ---
use core::arch::asm;

fn main() {
    let mut p: u64 = 100_000_000;
    unsafe {
        asm!("nop /*{0}*/", inout(reg) p);
    }
    println!("{}", p);
}
