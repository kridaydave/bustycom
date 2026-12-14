// kind = "pass"
// stdout = "2 1\n"
// exit = 0
//
// A trait impl whose self type is a vector naming the impl's own parameter:
// `impl<A> Mk for Vec<A>`. This was refused by name — a method is reached through the
// head of its self type, and a container's element is an element type with no
// instantiation slot to key an open shape against — and is now a header a call
// settles: the element binds `A` from the receiver. `impl<T: Clone> ToOwned for
// Vec<T>` is this shape.
//
// Both methods are here because the row has to prove the *whole* block is reached,
// not only its first method: a registration that files one method and drops the rest
// answers the second call with `E0599` about a method the source writes.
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
