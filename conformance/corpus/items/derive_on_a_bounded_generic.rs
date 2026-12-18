// kind = "pass"
// stdout = "-5\n-5\n"
// exit = 0
//
// A `#[derive]` over a **bounded** type parameter, with a default type argument and
// a `PhantomData` field — clap_builder's `RangedI64ValueParser`/`RangedU64ValueParser`:
//
//     #[derive(Copy, Clone, Debug)]
//     pub struct RangedI64ValueParser<T: TryFrom<i64> + Clone + Send + Sync = i64> { … }
//
// rustc's derive writes the *declaration's* bounds into the generated impl, because
// the impl names `Ranged<T>` and that type does not exist without them. This build
// wrote only the derived trait's bound on each parameter:
//
//     error[E0277]: the trait bound `T: TryFrom<i64>` is not satisfied
//
// Six clap sites were refused there (`value_parser.rs:1314` ×3, `:1513` ×3), and
// four more carried a `Clone` bound the same way. The generated header is now
// `impl<T: TryFrom<i64> + Clone + Copy> Copy for Ranged<T>` — the declared bounds,
// then the derived one.
//
// The last two lines are the reason `Copy` is here: a second read of `r` after
// `let c = r` is only accepted if the impl is really `Copy`, so an answer that
// dropped the trait would fail at the print rather than pass silently.
// ---
use std::marker::PhantomData;

#[derive(Copy, Clone, Debug)]
struct Ranged<T: TryFrom<i64> + Clone = i64> {
    lo: i64,
    target: PhantomData<T>,
}

fn main() {
    let r: Ranged = Ranged { lo: -5, target: PhantomData };
    let c = r;
    println!("{:?}", c.lo);
    println!("{:?}", r.lo);
}
