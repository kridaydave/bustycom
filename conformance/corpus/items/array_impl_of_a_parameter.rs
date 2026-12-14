// kind = "pass"
// stdout = "7 15 7 60\n9\n"
// exit = 0
//
// `impl<T: Show> Show for [T; 3]` — a trait impl whose self type is an array of
// the impl's own parameter, at a written length. The header is a template a call
// settles: the element position binds `T`, the length is part of the key (the
// `[T; 2]` impl beside it answers only twos), and the length is a value the body
// reads. The receiver is a `&self`, so every element read here is a read through
// a reference to an array whose element is still open — the shape `&{type
// parameter}` has, not the one-word reference to a settled primitive.
//
// `ArrayVisitor<[A; 3]` is serde's own header: an array of a parameter as a *type
// argument* rather than as the self type, which settles `A` through two rows
// rather than one. `[T; 0]` is the impl no element bound constrains, and `head`
// takes the array behind a reference, which is where the reference's pointee row
// carries the parameter.
// ---
trait Show {
    fn show(&self) -> i64;
}

struct Val(i64);

impl Show for Val {
    fn show(&self) -> i64 {
        self.0
    }
}

struct ArrayVisitor<A> {
    a: A,
}

impl<T: Show> Show for [T; 3] {
    fn show(&self) -> i64 {
        self[0].show() + self[1].show() + self[2].show()
    }
}

impl<T: Show> Show for [T; 2] {
    fn show(&self) -> i64 {
        self[0].show() * self[1].show()
    }
}

impl<T> Show for [T; 0] {
    fn show(&self) -> i64 {
        7
    }
}

impl<A: Show> Show for ArrayVisitor<[A; 3]> {
    fn show(&self) -> i64 {
        self.a[0].show() + self.a[1].show() + self.a[2].show()
    }
}

fn head<T: Show>(a: &[T; 3]) -> i64 {
    a[0].show()
}

fn main() {
    let three: [Val; 3] = [Val(1), Val(2), Val(4)];
    let two = [Val(3), Val(5)];
    let empty: [u8; 0] = [0; 0];
    let visitor = ArrayVisitor { a: [Val(10), Val(20), Val(30)] };
    println!("{} {} {} {}", three.show(), two.show(), empty.show(), visitor.show());
    println!("{}", head(&[Val(9), Val(8), Val(7)]));
}
