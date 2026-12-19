// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// `impl<F: Copy + FnOnce(TokenMarker) -> u8> Peek for F` beside `impl Peek for End`
// is a pair rustc tells apart: a call bound admits a closure, a function pointer or
// a function item, and a nominal type is none of them.
//
// Coherence asked what a parameter promises through `param_bounds`, which read the
// set's `bounds` and `applied` fields and never `param.call`: the `Fn`-bounded
// parameter read as unbounded, the blanket covered `End`, and the pair was `E0119`
// where rustc accepts. syn 3.0.10 writes this header twice over
// (`lookahead.rs:322`/`:336` for `Peek`, `:348`/`:350` for `Sealed`, repeated at
// `ext.rs:118`/`:134`) and its lookahead is in the parser's spine.
//
// The function item at the end is the other direction: the blanket still answers a
// callable, so this reads the missing field rather than withdrawing the impl.
// ---
trait Token {}

enum TokenMarker {}

struct End;

impl Copy for End {}

impl Clone for End {
    fn clone(&self) -> End {
        *self
    }
}

impl Token for End {}

trait Peek {
    type Token: Token;

    fn tag(&self) -> u8 {
        0
    }
}

trait Sealed {}

impl Peek for End {
    type Token = End;

    fn tag(&self) -> u8 {
        5
    }
}

impl<F: Copy + FnOnce(TokenMarker) -> u8> Peek for F {
    type Token = End;
}

impl<F: Copy + FnOnce(TokenMarker) -> u8> Sealed for F {}

impl Sealed for End {}

fn make(_marker: TokenMarker) -> u8 {
    5
}

fn assert_sealed<S: Sealed>(s: S) -> S {
    s
}

fn main() {
    let picker = make;
    assert_sealed(picker);
    println!("{}", End.tag());
}
