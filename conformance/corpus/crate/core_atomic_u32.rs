// kind = "refuse"
// code = "BUSTY002"
// stdout = "1\n"
// exit = 0
//
// This build models `AtomicBool`, `AtomicUsize`, `AtomicU64`, `AtomicIsize`,
// `AtomicI64` and `Ordering`; the other integer widths are absent. It is the
// width that is refused, not the module: `AtomicU64` resolves through the same
// path.
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops at
// the import and never reaches it, which is what a `refuse` case records.
// ---
use core::sync::atomic::AtomicU32;

fn main() {
    let cell = AtomicU32::new(0);
    cell.store(1, core::sync::atomic::Ordering::SeqCst);
    println!("{}", cell.load(core::sync::atomic::Ordering::SeqCst));
}
