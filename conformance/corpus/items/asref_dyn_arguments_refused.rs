// kind = "refuse"
// code = "BUSTY002"
// stdout = "ok\n"
// exit = 0
//
// One type, two `AsRef` impls whose arguments are trait objects: rustc accepts
// both — `AsRef<dyn Error>` and `AsRef<dyn Error + Send + Sync>` are two trait
// arguments — and this build refuses the `&dyn` a method returns, which is the
// unimplemented surface `BUSTY002` names. It must refuse *only* that: the pair
// used to report `E0119` as well, because an argument written in an `impl`
// header that this build cannot spell left the header argument-less, so the two
// impls described one type. `anyhow`'s `Error` is this exact pair
// (`src/error.rs:1055` and `:1062` in 1.0.105).
//
// The corpus's verdict reads the first diagnostic, so the absence of `E0119` is
// held by `compiler/crates/busty-driver/tests/asref_dyn_arguments.rs`, which
// reads the whole stderr.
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
