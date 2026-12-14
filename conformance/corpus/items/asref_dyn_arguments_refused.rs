// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// One type, two `AsRef` impls whose arguments are trait objects: rustc accepts
// both — `AsRef<dyn Error>` and `AsRef<dyn Error + Send + Sync>` are two trait
// arguments — and the two impls do not collide, because an argument written in an
// `impl` header is compared as written rather than dropped, so the header of each
// impl still names its own object. `anyhow`'s `Error` is this exact pair
// (`src/error.rs:1055` and `:1062` in 1.0.105).
//
// `rustc 1.99.0` answers exit 0 and prints `ok`: `impl StdError for Wrap {}`
// writes no `description`, and rustc's `Error` provides one, so the coercion to
// `&dyn Error` has a table entry to point at. This row was written as a refusal
// when this build declared `description` required; the trait's body is now
// provided here too, so the row pins what rustc actually answers.
// ---
use std::error::Error as StdError;
use std::fmt;

#[derive(Debug)]
struct Wrap;

impl fmt::Display for Wrap {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("wrap")
    }
}

impl StdError for Wrap {}

impl AsRef<dyn StdError> for Wrap {
    fn as_ref(&self) -> &(dyn StdError + 'static) {
        self
    }
}

impl AsRef<dyn StdError + Send + Sync> for Wrap {
    fn as_ref(&self) -> &(dyn StdError + Send + Sync + 'static) {
        self
    }
}

fn main() {
    println!("ok");
}
