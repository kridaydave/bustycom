// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `*const T` as a parameter. The declaration itself was refused — `a raw pointer to
// {type parameter}` — because a raw pointer's pointee was only ever a settled
// element; a declaration names a parameter, and the instantiation is what settles
// it. The body reads through the pointer, so the width is the settled one and not a
// fallback.
// ---
unsafe fn read_at<T: Copy>(p: *const T) -> T {
    *p
}

fn main() {
    let x = 7i64;
    let p: *const i64 = &x;
    println!("{}", unsafe { read_at(p) });
}
