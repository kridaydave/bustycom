// kind = "refuse"
// stdout = "41\n"
// exit = 0
// code = "BUSTY002"
//
// The same borrow the `unsafe fn` in the row beside this one hands back, written
// in a **safe** function. rustc accepts it — the `unsafe` block inside the body
// is where the author takes the responsibility — and this build refuses it,
// because a safe function's body is the build's to prove and it has no lifetimes
// to prove it with. The refusal is the loud half of the rule: the `unsafe fn`
// spelling (`unsafe/unsafe_fn_hands_back_raw_borrow`) is the one that compiles.
// ---
use core::ptr::NonNull;

struct Table {
    n: u64,
}

fn view(p: NonNull<Table>) -> &'static Table {
    unsafe { &*p.as_ptr() }
}

fn main() {
    let table = Table { n: 41 };
    let p = NonNull::from(&table);
    println!("{}", view(p).n);
}
