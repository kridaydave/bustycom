// kind = "pass"
// stdout = "custom on fmt::Error\n"
// exit = 0
//
// serde's own `src/ser/fmt.rs` writes exactly this impl: serde's error trait
// against `fmt::Error`, whose method ignores the message. Two walls stand in the
// way of it and both are about the modelled `std::error::Error`. The trait requires
// `fmt::Error` to be `Debug` and `Display` and an `Error`, and this build had none
// of the three for `fmt::Error`, so the supertrait bound failed here where rustc
// satisfies it. The empty `impl std::error::Error for MyErr {}` in the row beside
// this one is the other wall: a provided method omitted by an impl.
// ---
use std::fmt::Display;

trait SerError: Sized + std::error::Error {
    fn custom<T>(msg: T) -> Self
    where
        T: Display;
}

impl SerError for std::fmt::Error {
    fn custom<T: Display>(_msg: T) -> Self {
        std::fmt::Error
    }
}

fn report<T: Display, E: SerError>(msg: T) -> E {
    E::custom(msg)
}

fn main() {
    let _e: std::fmt::Error = report("boom");
    println!("custom on fmt::Error");
}
