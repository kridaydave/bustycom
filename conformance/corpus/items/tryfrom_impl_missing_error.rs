// kind = "error"
// code = "E0046"
//
// `TryFrom` promises an `Error`, so an `impl` that writes only the method is the
// block rustc refuses as incomplete. The binding is the half a caller reads — the
// `Err` arm's type comes from it — and a build that took the impl without it would
// have to invent one.
// ---
use core::convert::TryFrom;

struct Unit8;

impl TryFrom<char> for Unit8 {
    fn try_from(_c: char) -> Result<Unit8, ()> {
        Ok(Unit8)
    }
}

fn main() {
    let _ = Unit8;
}
