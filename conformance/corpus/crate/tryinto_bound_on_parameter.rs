// kind = "pass"
// stdout = "42\n18\n10\n-1\n"
// exit = 0
//
// `TryInto` on the receiver side of a bound: `fn double<T: TryInto<i64>>(v: T)`
// converts the value it was handed, and the target is the one the bound's own
// argument names. The call is the method spelling inside a `match`, where no
// position says `Result<i64, _>` — so the width the range check runs against comes
// from the parameter's declaration and from nothing in the body.
//
// The four lines are the matrix in one program: a `i32`, a `u8` and a `i64` all
// fit, and `1i128 << 70` does not — the `Err` arm rustc reaches, whose payload is
// `TryFromIntError`. A build that answered the conversion without reading the
// bound would refuse all four as unreadable, and one that answered it as a
// widening would print `0` for the last line.
//
// `crate/tryfrom_bound_on_parameter.rs` is the same bound written from the
// associated-function side; this case is the method side, where `try_into` reaches
// the bound through rustc's blanket `impl<T, U> TryInto<U> for T where U:
// TryFrom<T>` and this build reads the same pair.
// ---
use std::fmt::Debug;

fn double<T: TryInto<i64>>(v: T) -> i64
where
    <T as TryInto<i64>>::Error: Debug,
{
    match v.try_into() {
        Ok(n) => n * 2,
        Err(_) => -1,
    }
}

fn main() {
    println!("{}", double(21i32));
    println!("{}", double(9u8));
    println!("{}", double(5i64));
    println!("{}", double(1i128 << 70));
}
