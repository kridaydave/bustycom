// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A crate-root re-export of a `#[macro_export]` macro, reached from a child module
// — anyhow's `pub use anyhow as format_err;` read from below: the alias is a name
// in the crate root's macro namespace, `use crate::format_err;` imports it into the
// module that writes the `use`, and a call there is the alias's arms.
// ---
#[macro_export]
macro_rules! anyhow {
    ($e:expr) => {
        $e + 1
    };
}

pub use anyhow as format_err;

mod user {
    use crate::format_err;

    pub fn answer() -> u8 {
        format_err!(4)
    }
}

fn main() {
    println!("{}", user::answer());
}
