// kind = "pass"
// stdout = "true\ntrue\ntrue\nfalse\ntrue\ntrue\ntrue\ntrue 7\n"
// exit = 0
//
// A `TypeId` crosses a crate boundary three ways, and each row fails on its own:
//
//   * `e_id()` against `TypeId::of::<E>()` — the identity the declared crate folds for
//     `E` equals the one this crate folds for the same, imported `E`. This is the
//     row that matters: an identity computed from anything local to a crate
//     (a def id, an address) answers `false` here, and `anyhow`'s
//     `Error::is::<E>()` answering `true` for the wrong `E` is that `false`'s
//     mirror image.
//   * `is_e(TypeId::of::<E>())` — a `TypeId` this crate computed travels *into*
//     the dependency, which is the signature a prelude type could not cross
//     before this build spelled one by path.
//   * `is_e(e_id())` / `is_e(f_id())` — the dependency's own answers are right.
//   * `kind_id()`, `deep_id()`, `u8_id()` — the same agreement for an enum, for a
//     type declared in a nested module, and for a type the compiler ships (`u8`),
//     where the two crates' identity comes from the builtin and not from a symbol.
//   * `tagged(…)` — a *public field* of a shipped type, which the image spells by
//     path and this crate resolves through its own floor, and `value` beside it so
//     a struct whose first field reads back is not all the row proves.
// ---
use core::any::TypeId;
use types::{deep_id, e_id, f_id, is_e, kind_id, tagged, u8_id, E, Kind};

fn main() {
    println!("{}", e_id() == TypeId::of::<E>());
    println!("{}", is_e(TypeId::of::<E>()));
    println!("{}", is_e(e_id()));
    println!("{}", is_e(f_id()));
    println!("{}", kind_id() == TypeId::of::<Kind>());
    println!("{}", deep_id() == TypeId::of::<types::inner::Deep>());
    println!("{}", u8_id() == TypeId::of::<u8>());
    let t = tagged(TypeId::of::<E>());
    println!("{} {}", t.id == TypeId::of::<E>(), t.value);
}
