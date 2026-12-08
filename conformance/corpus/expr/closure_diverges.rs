// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// A closure whose tail cannot complete has the return type `!`: the body diverges,
// nothing pins a return slot, and the finaliser must not report that slot as
// undetermined. rustc gives such a closure the return type `!`.
// ---
fn main() {
    let a = || loop {};
    let b = || 3;
    println!("{}", b());
    let never_called = a;
    let _unused = never_called;
}
