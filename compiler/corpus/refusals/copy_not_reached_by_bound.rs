// The direction that must keep refusing: a parameter whose bound chain never
// reaches `Copy` promises nothing about copying, so moving the value twice in one
// body is rustc's E0382 — with `x`'s own declaration as the reason ("`x` has type
// `T`, which does not implement the `Copy` trait"). A build that reads a marker off
// the *presence* of a bound rather than off the chain accepts this, and reads one
// value as two owners.
//
// Nothing here names `Copy` at all, so no `Copy` row exists when `Plain`'s
// supertrait list is read, which is the shape `p63` cannot produce and this one
// must not change.
trait Plain {}

impl Plain for u8 {}

fn pair<T: Plain>(x: T) -> (T, T) {
    (x, x)
}

fn main() {
    let (a, b) = pair(3u8);
    println!("{} {}", a, b);
}
