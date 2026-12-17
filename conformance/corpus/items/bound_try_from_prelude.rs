// kind = "pass"
// stdout = "1\n-7\n256\n"
// exit = 0
//
// `T: TryFrom<i64>` is a bound rustc's prelude puts in every crate's scope, and
// this build carried the trait's row without materialising it — so the name was
// a misspelling at a bound (`E0405 cannot find trait TryFrom in this scope`) and
// clap_builder's `RangedI64ValueParser<T: TryFrom<i64>>` could not be declared.
// The row is carried and the obligation is not judged: there is no `try_from`
// impl row here to judge it against, and refusing a bound rustc proves would
// refuse a program rustc compiles. `try_into()` itself still refuses by name, so
// nothing the bound enables can be miscompiled.
//
// The three instantiations are the three scalar widths the bound is written at
// (`i8`, `i16`, `u16`), and the values are small enough that every conversion
// fits: a build that answered the bound with one instantiation for all three
// would print the same number three times.
// ---
struct Ranged<T: TryFrom<i64> + Clone> {
    value: T,
}

fn narrow<T: TryFrom<i64> + Clone>(value: i64) -> T
where
    T: From<i8>,
{
    T::from(value as i8)
}

fn main() {
    let a: Ranged<i8> = Ranged { value: 1 };
    let b: Ranged<i16> = Ranged { value: -7 };
    let c: Ranged<u16> = Ranged { value: 256 };
    println!("{}", a.value);
    println!("{}", b.value);
    println!("{}", c.value);
    let _ = narrow::<i32>(3);
}
