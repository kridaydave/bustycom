// kind = "pass"
// stdout = "Wrapper(7)\n"
// exit = 0
//
// `Debug` on a user type reached through `{:?}`: the placeholder selects the
// `Debug` impl, and inside it `{:?}` on an integer renders it plainly.
// ---
use core::fmt::{self, Debug};

struct Wrapper {
    n: i64,
}

impl Debug for Wrapper {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "Wrapper({:?})", self.n);
        core::fmt::Result::Ok(())
    }
}

fn main() {
    let w = Wrapper { n: 7 };
    println!("{:?}", w);
}
