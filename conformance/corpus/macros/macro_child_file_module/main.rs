// kind = "pass"
// stdout = "11 22 5\n"
// exit = 0
//
// A `macro_rules!` written in a module's body is in textual scope for every `mod`
// that file declares after it, and a module's items may be another file: `bytes`
// writes `fmt_impl!` at the top of `fmt/mod.rs` and calls it in `fmt/debug.rs` and
// `fmt/hex.rs`, and `reqwest` writes `if_hyper!` at the crate root and calls it in
// `error.rs`. The scope is decided by the `mod` declaration the call sits below,
// not by the file the call is written in — and it crosses both an inline module
// (`nested` here) and a module whose items are a file of its own.
// ---
macro_rules! root_val {
    () => {
        11
    };
}

macro_rules! impl_val {
    ($name:ident, $value:expr) => {
        pub struct $name;

        impl $name {
            pub fn val(&self) -> i64 {
                $value
            }
        }
    };
}

mod child;

mod nested {
    macro_rules! inner_val {
        () => {
            5
        };
    }

    pub mod below;
}

fn main() {
    println!("{} {} {}", root_val!(), child::f(), nested::below::g());
}
