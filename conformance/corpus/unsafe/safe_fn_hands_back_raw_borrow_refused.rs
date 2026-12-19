// kind = "pass"
// stdout = "41\n"
// exit = 0
//
// The same borrow the `unsafe fn` in the row beside this one hands back, written
// in a **safe** function. It was refused while a returned reference was a claim
// the *signature* had to make, so a body that took the responsibility through an
// `unsafe` block could not say so; rustc accepts it, and registration now reads
// the source the body proves (a `&'static` return written as such, an `unsafe`
// block whose value is the address). Promoted from `refuse` when that rule was
// narrowed: the `unsafe fn` spelling beside it never needed the exception.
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
