// The optimisation barrier `zmij` writes: `asm!` over a template that is only a
// comment, with one `inout(reg)` place. The block assembles to nothing, so the
// operand is unchanged by it — the printed value is the barrier's own operand read
// back, which is rustc's answer as well.
use core::arch::asm;

fn barrier(x: u64) -> u64 {
    let mut p = x;
    unsafe {
        asm!("/*{0}*/", inout(reg) p);
    }
    p
}

fn main() {
    println!("{} {}", barrier(100_000_000), barrier(7));
}
