// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// The same header as `call_bound_names_a_parameter.rs`, written the way a crate that
// has more than one parameter to say it for writes it: the bounds in a `where` clause
// rather than inline, and a two-argument `Fn` bound rather than `FnOnce(..)`. `T` is
// still named nowhere but the call signature's output, so the slot is read out of that
// signature neither by its name nor by its position in the header.
//
// This build refused the inline one-argument form with `error[E0277]: the trait bound
// `F: Sealed` is not satisfied: `Peek` requires it`; a read that only knows the
// one-argument spelling would refuse this one the same way, which is the defect this
// case is for.
// ---
trait Token: Copy {
    fn id(self) -> u8;
}

trait Sealed {}

trait Peek: Sealed {
    type Token: Token;
    fn peek_id(self) -> u8;
}

struct Marker;

#[derive(Clone, Copy)]
struct End;

impl Token for End {
    fn id(self) -> u8 {
        9
    }
}

impl Sealed for End {}

impl Peek for End {
    type Token = Self;
    fn peek_id(self) -> u8 {
        self.id()
    }
}

impl<F, T> Peek for F
where
    F: Copy + Fn(Marker, u8) -> T,
    T: Token,
{
    type Token = T;
    fn peek_id(self) -> u8 {
        self(Marker, 1).id()
    }
}

impl<F, T> Sealed for F
where
    F: Copy + Fn(Marker, u8) -> T,
    T: Token,
{
}

fn wants<P: Peek>(p: P) -> u8 {
    p.peek_id()
}

fn main() {
    println!("{}", wants(End));
}
