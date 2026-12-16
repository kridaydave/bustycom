// Two `Into` bounds on one projection name two targets, and the call names none of
// them — `Self::Sig::into(bits)` is read as `as i64` around an answer nothing has
// settled — so rustc refuses it with `E0282 type annotations needed` rather than
// picking one: a pick would convert the value to whichever bound the compiler met
// first. The path form is the one a conversion written as an associated function
// takes, and the declaration's two bounds are what make it ambiguous.
trait A: Into<u64> {}

trait B: Into<u32> {}

impl A for u32 {}

impl B for u32 {}

trait Float {
    type Sig: A + B;

    fn target(bits: Self::Sig) -> i64 {
        Self::Sig::into(bits) as i64
    }
}

struct S;

impl Float for S {
    type Sig = u32;
}

fn main() {
    println!("{}", S::target(3u32));
}
