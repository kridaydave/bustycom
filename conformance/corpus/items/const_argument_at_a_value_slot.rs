// kind = "pass"
// stdout = "3 3\n"
// exit = 0
// ---
// A unit struct is a value *and* a type name, and rustc allows a written
// argument list on it: `Marker::<3>` is the one value of
// `struct Marker<const N: usize>;`, in a body as much as in a signature.
// quote 1.0.47 writes the shape at `runtime.rs:25-46`, where its four `BitOr`
// bodies answer `HasIterator::<false>` and `HasIterator::<true>`.
pub struct Marker<const N: usize>;

impl Marker<3> {
    pub fn width(&self) -> usize {
        3
    }
}

fn make() -> Marker<3> {
    Marker::<3>
}

fn main() {
    let m: Marker<3> = Marker::<3>;
    let n = make();
    println!("{} {}", m.width(), n.width());
}
