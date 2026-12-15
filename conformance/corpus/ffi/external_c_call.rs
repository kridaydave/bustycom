// kind = "pass"
// stdout = "7 5 7 5\n"
// exit = 0
// ---
// A call across the C ABI: `abs` and `strlen` are declared in an `extern "C"`
// block and linked from libc, so the call reaches a symbol this crate does not
// define. Each number is what rustc's own build of this program prints.
//
// The declaration is the symbol: `abs` is `abs` in the object, not this
// compiler's mangled name for the def, and the two calls are made with the C
// calling convention — `i32` in a GP register, a pointer in a GP register — which
// is why `strlen`'s `*const i8` is here beside `abs`'s scalar: one argument class
// from each half of SysV.
unsafe extern "C" {
    fn abs(i: i32) -> i32;
    fn strlen(s: *const i8) -> usize;
}

fn main() {
    let text = b"hello\0";
    let length = unsafe { strlen(text.as_ptr() as *const i8) };
    let once = unsafe { abs(-7) };
    let twice = unsafe { abs(once) };
    println!("{} {} {} {}", once, length, twice, unsafe { abs(5) });
}
