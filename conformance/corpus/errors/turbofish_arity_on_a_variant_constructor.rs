// kind = "error"
// code = "E0107"
//
// The neighbour of `E::<u8>::V(1)` that must keep refusing: a written list on
// the enum's path that does not fit the enum's parameters is rustc's `E0107`
// ("enum takes 1 generic argument but 2 generic arguments were supplied"), and
// reading the list as the type's must not turn a wrong count into an
// acceptance. The same door answers the count, so the code is rustc's.
// ---
enum E<T> {
    V(T),
}

fn main() {
    let _e = E::<u8, u16>::V(1);
}
