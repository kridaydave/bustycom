// kind = "pass"
// stdout = "ok 3\nerr 4 2\nstill 4\n"
// exit = 0
//
// `Arc`'s two arms on one block shape: `Ok` moves 3 out of the last strong handle,
// and the shared case hands 4 back with its count untouched and the value readable
// from the sibling that kept it. The counts here are atomic on the same word the
// weak release takes, so a paid-for double release shows up as a wrong count or a
// crash rather than as a wrong print.
// ---
use std::sync::Arc;

fn main() {
    let d = Arc::new(3i64);
    match Arc::try_unwrap(d) {
        Ok(v) => println!("ok {}", v),
        Err(_) => println!("err"),
    }
    let e = Arc::new(4i64);
    let f = Arc::clone(&e);
    match Arc::try_unwrap(e) {
        Ok(_) => println!("ok"),
        Err(r) => println!("err {} {}", *r, Arc::strong_count(&r)),
    }
    println!("still {}", *f);
}
