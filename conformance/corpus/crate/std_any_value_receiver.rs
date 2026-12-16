// kind = "pass"
// stdout = "true\ntrue\ntrue\nfalse\n"
// exit = 0
//
// `std::any::Any`, reached through the *value* receiver, which is the one a
// by-name refusal never let a program ask: the trait and its blanket
// `impl<T: 'static> Any for T` land in this unit, and the promoted
// `std_any_trait_refused.rs` beside this row is the reference receiver that pins
// rustc's probe order.
//
// Here `x.type_id()` on a `Val` is `TypeId::of::<Val>()` from the blanket row the
// trait ships with, and the bound row is the shape a crate actually writes —
// `fn is_val<T: Any>(value: &T)` — and the last line is the negative, so a
// `TypeId` that answered every question `true` fails here rather than passing.
// ---
use std::any::Any;

struct Val(u32);

struct Other;

fn is_val<T: Any>(value: &T) -> bool {
    value.type_id() == std::any::TypeId::of::<Val>()
}

fn main() {
    let value = Val(1);
    println!("{}", value.type_id() == std::any::TypeId::of::<Val>());
    println!("{}", is_val(&value));
    let n: u32 = 7;
    println!("{}", n.type_id() == std::any::TypeId::of::<u32>());
    println!("{}", value.type_id() == std::any::TypeId::of::<Other>());
}
