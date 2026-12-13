// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// This build models `AtomicBool`, `AtomicUsize`, `AtomicU64`, `AtomicIsize`,
// `AtomicI64` and, since the six sub-word widths landed, `AtomicU8`, `AtomicU16`,
// `AtomicU32`, `AtomicI8`, `AtomicI16` and `AtomicI32`. This case was a refusal
// until then: the import of `AtomicU32` was the wall, so the program never ran.
// It is rustc's program and rustc's stdout now, through the `core` path, which
// is the module `std::sync::atomic` re-exports.
// ---
use core::sync::atomic::AtomicU32;

fn main() {
    let cell = AtomicU32::new(0);
    cell.store(1, core::sync::atomic::Ordering::SeqCst);
    println!("{}", cell.load(core::sync::atomic::Ordering::SeqCst));
}
