// The `Copy` twin of `closure_mut_capture_clone.rs`: `&mut i64` is never `Copy`,
// because a copy of it would be two live exclusive references to one place, so a
// closure that captures a local by `&mut` satisfies no `Copy` bound either. Both
// markers are refused through the same per-capture walk, and this row fails on its
// own if only one of the two is told about the exclusive borrow.
fn need_c<T: Copy>(_: T) {}

fn main() {
    let mut x = 1i64;
    let c = || {
        x += 1;
    };
    need_c(c);
    println!("{}", x);
}
