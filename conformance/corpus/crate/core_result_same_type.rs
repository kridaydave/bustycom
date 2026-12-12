// kind = "pass"
// stdout = "7 4 2\n0\n"
// exit = 0
//
// `core::result::Result` is the prelude's `Result`, reached by the path rustc's
// library declares it at. This build declares it once — under `std`, beside the
// formatter floor — and re-exports it from `core`, so the two spellings and the
// bare prelude name are one `DefId` and a value of one is a value of the other.
// That is what the four crossings here check: a `Result` made by the prelude name
// in one module, one made through `std::result`, and one made through an alias of
// the `core` path all arrive at a function whose parameter is written with the
// `core` path. A second declaration under `core` would type as a different type
// and every call would be E0308.
// ---
mod plain {
    pub fn make() -> Result<i32, i32> {
        Ok(7)
    }
}

mod aliased {
    use core::result::Result as Outcome;

    pub fn make() -> Outcome<i32, i32> {
        Ok(2)
    }
}

use core::result::Result;

fn read(value: Result<i32, i32>) -> i32 {
    match value {
        Ok(number) => number,
        Err(_) => -1,
    }
}

fn shipped() -> std::result::Result<i32, i32> {
    Ok(4)
}

fn main() {
    println!("{} {} {}", read(plain::make()), read(shipped()), read(aliased::make()));
    println!("{}", read(Ok(1)) + read(Err(2)));
}
