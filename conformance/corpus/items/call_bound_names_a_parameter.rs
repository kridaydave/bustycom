// kind = "pass"
// stdout = "9\n"
// exit = 0
//
// A parameter that appears nowhere but the output of another parameter's call
// bound: `impl<F: Copy + FnOnce(Marker) -> T, T: Token> Peek for F`. rustc accepts
// the header because a call bound's output is the one position a parameter may
// stand in alone — the input form `FnOnce(T) -> T` is E0207, `the type parameter T
// is not constrained` — so the signature is where `T` is read from.
//
// This build settled `F` from the self type and left `T` empty, then read the empty
// slot's bounds as refuted, so `Peek`'s supertrait `Sealed` was answered with:
//
//     error[E0277]: the trait bound `F: Sealed` is not satisfied: `Peek` requires it
//
// It is syn's own header pair (`lookahead.rs:322`/`:336` and `:348`/`:350`, repeated
// at `ext.rs:118`/`:134`): the concrete `impl Peek for End` beside the blanket one.
// The value printed is the concrete row's, so a build that accepted the header and
// confused the two impls answers with the wrong number rather than passing quietly.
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

impl<F: Copy + FnOnce(Marker) -> T, T: Token> Peek for F {
    type Token = T;
    fn peek_id(self) -> u8 {
        self(Marker).id()
    }
}

impl<F: Copy + FnOnce(Marker) -> T, T: Token> Sealed for F {}

fn wants<P: Peek>(p: P) -> u8 {
    p.peek_id()
}

fn main() {
    println!("{}", wants(End));
}
