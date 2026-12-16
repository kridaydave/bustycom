// Two bounds on one projection name two targets, so the conversion has no single
// answer and rustc refuses it with `E0282 type annotations needed` rather than
// picking one — a pick would convert the value to whichever bound the compiler met
// first. The declaration is what is read here, so it is the declaration's two
// bounds that make the call ambiguous.
trait A: Into<u64> {}

trait B: Into<u32> {}

impl A for u32 {}

impl B for u32 {}

trait Float {
    type Sig: A + B;

    fn target(bits: Self::Sig) -> i64 {
        bits.into() as i64
    }
}

struct S;

impl Float for S {
    type Sig = u32;
}

fn main() {
    println!("{}", S::target(3u32));
}
