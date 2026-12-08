// kind = "error"
// code = "E0221"
//
// Two bounds on one parameter declare an associated type of the same name, so
// `T::Out` names neither.
// ---
trait Left {
    type Out;
    fn left(&self) -> i64;
}

trait Right {
    type Out;
    fn right(&self) -> i64;
}

fn pick<T: Left + Right>(x: &T) -> T::Out {
    x.left();
    x.right();
    1
}

fn main() {
    println!("x");
}
