// `asm!` with `options(…)`: rustc reads an option as a promise about the block
// (no stack, no flags, no memory), and a comment-only template promises nothing
// and needs nothing. Refused naming `options` rather than the macro, so the wall
// says which part of `asm!` this build does not carry.
use core::arch::asm;

fn main() {
    let mut p: u64 = 100_000_000;
    unsafe {
        asm!("/*{0}*/", inout(reg) p, options(nostack));
    }
    println!("{}", p);
}
