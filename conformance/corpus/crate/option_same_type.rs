// kind = "pass"
// stdout = "7 4 2\n"
// exit = 0
//
// `core::option::Option` is the prelude's `Option`, reached by the path rustc's
// library declares it at — the same shape `core_result_same_type.rs` holds for
// `Result`. This build declares `Option` once, in the `std` source, and re-exports
// it from `core`, so the import, the bare prelude name and an alias of the `core`
// path are one `DefId`.
//
// Both directions are crossed here. A value built by the bare prelude name in a
// module with no import arrives at a parameter whose type is written
// `core::option::Option`, and values built through the `core` path and through an
// alias of it arrive at a parameter written with the bare name. A second
// declaration under `core` — the failure TBE-414 named — would type as a different
// type and every call would be E0308.
// ---
mod plain {
    pub fn make() -> Option<i32> {
        Some(7)
    }
}

mod core_spelled {
    use core::option::Option;

    pub fn make() -> core::option::Option<i32> {
        Some(4)
    }

    pub fn read(value: Option<i32>) -> i32 {
        value.unwrap_or(-1)
    }
}

mod aliased {
    use core::option::Option as Choice;

    pub fn make() -> Choice<i32> {
        Some(2)
    }
}

fn bare_read(value: Option<i32>) -> i32 {
    value.unwrap_or(-1)
}

fn main() {
    println!("{} {} {}", core_spelled::read(plain::make()), bare_read(core_spelled::make()), bare_read(aliased::make()));
}
