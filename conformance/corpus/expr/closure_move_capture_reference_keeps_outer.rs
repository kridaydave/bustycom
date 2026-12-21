// kind = "pass"
// stdout = "outer 42\ninner 41\n"
// exit = 0
//
// A reference captured by `move` and read after the closure was built killed the
// program with SIGSEGV (exit -11, nothing printed) where rustc prints
// `outer 42\ninner 41`.
//
// This is the shape that separates a wrong value from a crash: a reference is
// `Copy`, so the take zeroed the pointer rather than the pointee, and the outer read
// dereferenced it. The closure's own call is still right on both sides, so the
// outer line is the whole difference.
// ---
fn main() {
    let v = 41u64;
    let r = &v;
    let f = move || *r;
    println!("outer {}", *r + 1);
    println!("inner {}", f());
}
