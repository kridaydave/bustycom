// kind = "pass"
// stdout = "true\ntrue\ntrue\nfalse\n"
// exit = 0
//
// Promoted 2026-12-17: `std::any::Any` is built, so the wall this row pinned — a
// name refused because `(&x).type_id()` answered `TypeId::of::<&Val>()` where
// rustc answers `Val` — is gone. The trait is what `clap_builder 4.6.10`'s
// `src/parser/matches/arg_matches.rs` imports on its first line, and that crate
// stops there once its dependencies build.
//
// What the row proves now is the *reference* receiver, which is the half the
// by-name refusal kept out of reach. rustc's probe list is a list of receiver
// types: for a `&Val` receiver its first two entries are both `&Val` — the
// reference taking `self`, and the pointee taking `&self`, whose receiver type
// *is* the reference — and `Any::type_id` is the second. A lookup that asks the
// written reference with any receiver shape finds the blanket row's instance for
// `&Val` first and answers the reference's own `TypeId`, which is why every line
// here fails at once under the old order and passes under rustc's.
//
// The value receiver is `std_any_value_receiver.rs`; `expr/
// iter_into_iterator_for_reference.rs` is the other half of the same order — an
// impl for `&Bag` whose `into_iter` takes `self`, which the by-value pass must
// still answer before it asks for any borrow.
// ---
use std::any::Any;

struct Val(u32);

struct Other;

fn is_val<T: Any>(value: &T) -> bool {
    value.type_id() == std::any::TypeId::of::<Val>()
}

fn main() {
    let value = Val(1);
    println!("{}", (&value).type_id() == std::any::TypeId::of::<Val>());
    println!("{}", is_val(&value));
    let n: u32 = 7;
    println!("{}", (&n).type_id() == std::any::TypeId::of::<u32>());
    println!("{}", (&value).type_id() == std::any::TypeId::of::<Other>());
}
