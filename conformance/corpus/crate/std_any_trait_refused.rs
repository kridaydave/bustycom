// kind = "refuse"
// code = "BUSTY002"
// stdout = "true\n"
// exit = 0
// phrase = "so the trait has to wait on rustc's receiver rule"
//
// `std::any::Any` — the first line of `clap_builder 4.6.10`'s
// `src/parser/matches/arg_matches.rs`, which is where that crate stops once its
// dependencies build. The trait itself is small: one method, `TypeId::of` of the
// implementing type, and rustc answers it for every `'static` type through one
// blanket `impl<T: 'static> Any for T`. This build's method lookup probes the
// receiver *as written* as the impl's self type, so with that blanket row
// `(&x).type_id()` answers `TypeId::of::<&Val>()` where rustc answers `Val`, and
// `Box<dyn Any>::type_id()` answers the box's own type. A wrong `TypeId` in the one
// trait whose job is telling types apart is a worse answer than a missing name, so
// the trait is refused by name with the rule it waits on: rustc's first probe step
// is the by-value receiver, which makes a `&T` receiver name the payload type
// before it names the reference. `dyn Any`'s inherent `downcast_ref` is the other
// half of the surface a caller actually reaches.
//
// `busty-typeck`'s order is deliberate — reading the pointee first is what hid
// every `impl Trait for &Bag` — so the row is a front-end change, not a prelude
// one, and the program below is the shape it must answer before `Any` lands.
//
// The `stdout` and `exit` lines are what rustc does with this program; bustc stops
// at the import and never reaches them, which is what a `refuse` case records.
// ---
use std::any::Any;

struct Val(u32);

fn is_val<T: Any>(value: &T) -> bool {
    value.type_id() == std::any::TypeId::of::<Val>()
}

fn main() {
    println!("{}", is_val(&Val(1)));
}
