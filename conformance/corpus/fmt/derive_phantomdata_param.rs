// kind = "pass"
// stdout = "P(PhantomData<u8>) P(PhantomData<u64>)\n"
// exit = 0
//
// `PhantomData<T>`'s `{:?}` is `PhantomData<` + rustc's `type_name` for `T` +
// `>`, so a derive over a `PhantomData` field of a *type parameter* has to ask
// the instantiation: `struct P<T>(PhantomData<T>)` prints `PhantomData<u8>` for
// `P<u8>` and `PhantomData<u64>` for `P<u64>`. Both are one declaration and two
// texts, which is what makes this the case a derive that spelled the argument
// from the source cannot answer — it printed `PhantomData<T>` for both.
//
// This is the first refusal clap_builder 4.6 meets today: `EnumValueParser<E>`,
// `RangedI64ValueParser<T>`, `RangedU64ValueParser<T>` and
// `_infer_ValueParser_for<T>` all carry a `PhantomData` of a type parameter under
// `#[derive(Debug)]`. The instantiation is written as a typed `let` rather than a
// turbofish, because this build settles type arguments only for a function item
// and `P::<u8>(…)` would refuse for a reason that has nothing to do with the
// derive.
// ---
use core::marker::PhantomData;

#[derive(Debug)]
struct P<T>(PhantomData<T>);

fn main() {
    let a: P<u8> = P(PhantomData);
    let b: P<u64> = P(PhantomData);
    println!("{:?} {:?}", a, b);
}
