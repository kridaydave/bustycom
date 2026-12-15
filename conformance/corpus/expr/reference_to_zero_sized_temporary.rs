// kind = "pass"
// stdout = "9 0\n"
// exit = 0
//
// A reference to a zero-sized value that is not a place. Taking a borrow of a
// unit struct's own value is rustc's temporary-lifetime extension: the value goes
// in a temporary and the borrow reads that. This build refused the shape ("a
// borrow of a temporary (the temporary-lifetime rule)"), and for a zero-sized
// value the reason that rule is confined — a temporary's slot is never dropped,
// so an owning value would leak — cannot bite: the slot holds no bytes and
// releases nothing.
// ---
#[derive(Clone, Copy)]
struct Z;

fn main() {
    let r = &Z;
    let d = *r;
    let _ = d;
    let m = &mut Z;
    *m = Z;
    println!("{} {}", 9, 0);
}
