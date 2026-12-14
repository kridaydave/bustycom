// kind = "pass"
// stdout = "err negative\nok 6\n"
// exit = 0
//
// The spelling anyhow's own macros write: a variant imported by name into a
// private module (`pub use core::result::Result::Err;`) and reached from a body
// through `$crate::private::Err(..)`. A variant a module bound is a value under
// that module, so the qualified path is the constructor and not a miss.
// ---
mod private {
    pub use core::result::Result::Err;
}

macro_rules! fail {
    ($e:expr) => {
        return $crate::private::Err($e)
    };
}

fn checked(n: i64) -> Result<i64, &'static str> {
    if n < 0 {
        fail!("negative");
    }
    Ok(n * 2)
}

fn main() {
    match checked(-1) {
        Ok(v) => println!("ok {}", v),
        Err(e) => println!("err {}", e),
    }
    match checked(3) {
        Ok(v) => println!("ok {}", v),
        Err(e) => println!("err {}", e),
    }
}
