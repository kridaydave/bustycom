// kind = "refuse"
// code = "BUSTY002"
// stdout = "2 1\n"
// exit = 0
//
// A trait impl whose self type is a container naming the impl's own parameter:
// `impl<A> Mk for Vec<A>`. rustc dispatches the call; this build cannot, because a
// method is reached through the head of its self type and a container's element is an
// element type, which holds a parameter but no instantiation slot to key an open
// shape against. Refused where the header is written, naming the shape — registered
// silently it would answer every caller with `E0599: no method named `mk`` about a
// method the source does write. `impl<T: Clone> ToOwned for Vec<T>` is this shape.
// ---
trait Mk {
    fn mk(&self) -> usize;
    fn tag(&self) -> usize;
}

impl<A> Mk for Vec<A> {
    fn mk(&self) -> usize {
        2
    }

    fn tag(&self) -> usize {
        1
    }
}

fn main() {
    let mut v: Vec<u8> = Vec::new();
    v.push(1u8);
    println!("{} {}", v.mk(), v.tag());
}
