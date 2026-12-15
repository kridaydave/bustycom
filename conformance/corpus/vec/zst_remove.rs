// kind = "pass"
// stdout = "1 0\n"
// exit = 0
//
// `remove` over a zero-sized element: the element taken out is `()`, the tail does
// not move, and the length drops by one. The value the statement hands back has no
// slot to land in — the frame gives a zero-byte local no storage — so a build that
// stores it anyway names a local that was never allocated, and the load it stored
// reads eight bytes through the null buffer first.
// ---
struct Marker;

fn main() {
    let mut values: Vec<Marker> = Vec::new();
    values.push(Marker);
    values.push(Marker);
    values.push(Marker);
    let _taken = values.remove(1);
    let _first = values.remove(0);
    println!("{} {}", values.len(), core::mem::size_of::<Marker>());
}
