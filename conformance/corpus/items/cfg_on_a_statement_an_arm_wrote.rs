// kind = "pass"
// stdout = "kept\nok\n"
// exit = 0
//
// rustc judges a `#[cfg]` in a macro's output against the crate's own cfg set, and
// it does not care whether the attribute came from the transcriber or from the
// caller: `cfg` is not hygienic. `memchr` writes its logging shim this way —
// `debug!` is `log!(log::debug!(…))` and `log!` is `#[cfg(feature = "logging")] {
// … }` — so with `logging` off the whole block is dead, including the `log::debug!`
// this build cannot expand.
//
// Both splices matter: `log!(…)` in statement position reaches the statement walk
// and `debug!(…)` reaches the expression walk, because its arm's body is the tail
// expression of a block. Before this both kept the gated block and refused
// `log::debug!` by name.
//
// The `live!` call is the direction that keeps the fix honest: a `#[cfg]` that
// holds is still a block this build compiles, so the answer cannot become "a block
// an arm wrote is dropped".
// ---
macro_rules! log {
    ($($tt:tt)*) => {
        #[cfg(feature = "logging")]
        {
            $($tt)*
        }
    }
}

macro_rules! debug {
    ($($tt:tt)*) => { log!(log::debug!($($tt)*)) }
}

macro_rules! live {
    ($($tt:tt)*) => {
        #[cfg(not(feature = "logging"))]
        {
            $($tt)*
        }
    }
}

fn main() {
    debug!("dead {}", 1);
    log!(let dead: u8 = "not a number";);
    live!(println!("kept"));
    println!("ok");
}
