//! `{}` of a value a statement built and of a binding it borrows. The temporary is
//! released once its bytes are written, so its destructor prints after the text;
//! the binding is dropped where it was declared, not by the format call. Both are
//! rustc's order, and the second is why a `{}` borrows rather than moves.
//!
//! The sink each `println!` opens is released with it, which no output here can
//! show — `compiler/corpus/README.md` records that, and a unit test in `busty-store`
//! pins the intrinsic numbering the release depends on.

use core::fmt::{self, Display};

struct Loud {
    v: i64,
}

impl Display for Loud {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "loud {}", self.v);
        fmt::Result::Ok(())
    }
}

impl Drop for Loud {
    fn drop(&mut self) {
        println!("drop {}", self.v);
    }
}

fn main() {
    println!("{}", Loud { v: 1 });
    let held = Loud { v: 2 };
    println!("{}", held);
    println!("still {}", held.v);
}
