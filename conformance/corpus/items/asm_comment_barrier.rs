// kind = "pass"
// stdout = "100000000 7\n1000000000\n-3\n"
// exit = 0
//
// `asm!` as the optimisation barrier `zmij` writes: a template that is only a
// comment, over one `inout(reg)` place. The block assembles to no instruction, so
// the operand keeps its value — the three lines here are that value read back
// after the barrier, which is rustc's answer too. The template's `{0}`/`{0:e}`
// placeholder lives inside the comment, so it is never an instruction.
// ---
use core::arch::asm;

fn barrier_i(x: u64) -> u64 {
    let mut p = x;
    unsafe {
        asm!("/*{0}*/", inout(reg) p);
    }
    p
}

fn main() {
    println!("{} {}", barrier_i(100_000_000), barrier_i(7));
    let mut d: i64 = 1_000_000_000;
    unsafe {
        asm!("/*{0:e}*/", inout(reg) d);
    }
    println!("{}", d);
    let mut e: i32 = -3;
    unsafe {
        asm!("/*{0}*/", inout(reg) e);
    }
    println!("{}", e);
}
