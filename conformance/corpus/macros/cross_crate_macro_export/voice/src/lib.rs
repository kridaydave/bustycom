// The macros a dependent reaches through the metadata image. `shout` is exported
// from a submodule, so its name is at this crate's root and nowhere else.
pub mod inner {
    #[macro_export]
    macro_rules! shout {
        () => { 7 };
        ($e:expr) => { $e + 1 };
    }

    // `$crate` is this crate's root even in the crate that invokes it.
    #[macro_export]
    macro_rules! use_helper {
        () => { $crate::helper() + 1 };
    }

    // A definition inside a transcriber: the inner macro's `$crate` is this crate
    // too, because that is where the arms were written.
    #[macro_export]
    macro_rules! crate_root {
        () => {
            macro_rules! tri { ($t:expr) => { $crate::helper() + $t }; }
        };
    }

    #[macro_export]
    macro_rules! sum_frag {
        ($($e:expr),*) => { 0 $(+ $e)* };
    }

    // A macro of this crate invoked by bare name inside another one: the
    // invocation resolves in the crate that wrote the arms, not the caller's.
    #[macro_export]
    macro_rules! twice {
        ($e:expr) => { sum_frag!($e, $e) };
    }

    // An item, written where the invocation stands: `serde_json` reaches
    // `forward_to_deserialize_any!` this way.
    #[macro_export]
    macro_rules! make_fn {
        ($name:ident, $v:expr) => {
            pub fn $name() -> i32 {
                $v
            }
        };
    }

    // Items of an `impl` block, which is where a dependent's method list comes
    // from.
    #[macro_export]
    macro_rules! impl_methods {
        ($($m:ident => $v:expr),*) => {
            $(pub fn $m(&self) -> i32 { $v })*
        };
    }
}

pub fn helper() -> i32 {
    41
}

// A call above its own definition: `#[macro_export]` is crate-root scope, so the
// definition does not have to be written first.
pub fn early() -> i32 {
    shout!()
}
