// kind = "error"
// code = "E0277"
//
// The direction that must keep refusing: the same enum with two `From` impls and
// a `?` whose error type neither impl covers. Neither argument is the operand's
// type, so there is no conversion and rustc reports `E0277` (`E: From<Other>` is
// not satisfied).
//
// This is the case a lookup that answered "the enum has a `From` impl, so convert"
// would accept — the selection must be a pair, not a self type.
// ---
struct One;
struct Two;
struct Other;

enum E {
    A(One),
    B(Two),
}

impl From<One> for E {
    fn from(_e: One) -> E {
        E::A(One)
    }
}

impl From<Two> for E {
    fn from(_e: Two) -> E {
        E::B(Two)
    }
}

fn other() -> Result<(), Other> {
    Err(Other)
}

fn f() -> Result<(), E> {
    other()?;
    Ok(())
}

fn main() {
    let _ = f();
}
