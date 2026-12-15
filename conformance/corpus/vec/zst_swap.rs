// kind = "pass"
// stdout = "3 0\n"
// exit = 0
//
// `swap` over a zero-sized element. There are no bytes to move and every element
// address is the buffer's own — which for a `Vec<Marker>` is a null pointer,
// because a stride of zero has nothing to allocate — so the statement is its two
// bounds checks and the length it started with. A build that carries the
// element's bytes through a temporary anyway loads eight of them through that
// null address and dies with SIGSEGV (exit 139), and this row counts that as a
// failure rather than as a pass: the `0` is `size_of::<Marker>()`, which is what
// makes "no bytes" the case's own claim and not a comment about one.
// ---
struct Marker;

fn main() {
    let mut values: Vec<Marker> = Vec::new();
    values.push(Marker);
    values.push(Marker);
    values.push(Marker);
    values.swap(0, 2);
    values.swap(2, 2);
    values.swap(1, 0);
    println!("{} {}", values.len(), core::mem::size_of::<Marker>());
}
