// kind = "pass"
// stdout = "true\n3\n"
// exit = 0
//
// A type published through a `pub use` out of a private module is the same type
// the dependency compiled an impl and a `TypeId` for, and its record carries the
// dependency's own symbol: `held_id`'s `TypeId::of::<Held>()` and this crate's
// `TypeId::of::<helper::Held>()` are one number, exactly as they are in one
// compilation.
//
// The same record is what makes `held_id` callable at all: its return type is
// `core::any::TypeId`, a type this compiler ships rather than one the image
// declares, and a re-exported item's signature is spelled by the same walk a
// declared one is. Without it the image withheld `held_id` as
// `unspellable` — a function a dependent is told about but cannot call.
// ---
fn main() {
    println!("{}", helper::held_id() == core::any::TypeId::of::<helper::Held>());
    let held = helper::Held { n: 3 };
    println!("{}", held.n);
}
