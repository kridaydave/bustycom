// kind = "pass"
// stdout = "u8\nu64\ncore::option::Option<u8>\nfmt_any_type_name::Unit\n&[u8]\n"
// exit = 0
//
// `core::any::type_name::<T>()` is the *instantiation's* name: one declaration,
// one signature, and a text that differs per `T`. `tn` is generic and its body
// names `T`; the two calls print `u8` and `u64`, which is the whole point — a
// compiler that answered the parameter's own spelling printed `u8` twice, and
// answering at the declaration is a silent wrong string rather than a wrong
// shape. The other three rows are rustc's spelling rules: a named type carries
// its crate and module path (`fmt_any_type_name::Unit`, `core::option::Option`),
// and a lifetime is elided (`&[u8]`, never `&'static [u8]`).
//
// The name is computed where the type is settled — the backend's own entry for
// the call site — so this file is also the differential for the renderer: every
// row here is rustc 1.99's bytes, taken from the same program compiled by rustc.
// ---
use core::any::type_name;

struct Unit;

fn tn<T>() -> &'static str {
    type_name::<T>()
}

fn main() {
    println!("{}", tn::<u8>());
    println!("{}", tn::<u64>());
    println!("{}", type_name::<Option<u8>>());
    println!("{}", type_name::<Unit>());
    println!("{}", type_name::<&[u8]>());
}
