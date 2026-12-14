// kind = "pass"
// stdout = "true true false\n"
// exit = 0
//
// One type's `TypeId`, folded inside the crate that declares it and read back over
// a dependency boundary: `types` answers `bool`s computed from `TypeId::of::<E>()`
// in separate bodies, and this crate links that library's objects and runs them.
// The identity has to be one number for the type rather than one per call site —
// the first row fails if `of::<E>()` disagreed with itself across two functions,
// and the third fails if the identity were one constant for every `T`.
//
// `TypeId` itself stays inside the library on purpose: it is a prelude type, and a
// prelude type is spliced per crate, so a *public* signature that names one has no
// spelling in the metadata image this build writes (`BUSTY002`). What crosses here
// is the answer, not the id — which is also what `anyhow` needs, because its
// `TypeId` values are computed and compared inside one crate's instantiations of
// its own generic machinery.
// ---
use types::{e_equals_f, e_id_differs_from_f, is_e_folded_twice};

fn main() {
    println!("{} {} {}", is_e_folded_twice(), e_id_differs_from_f(), e_equals_f());
}
