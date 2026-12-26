// kind = "pass"
// stdout = "second\n"
// exit = 0
// ---
//
// A `macro_rules!` written inside a function body, with a repetition and the
// qualified `std::stringify!` spelling: clap_builder's debug assertions define
// a `checker!` macro this way, and its expansion must resolve the local
// definition rather than reporting the invocation's tokens as bad expressions.
fn main() {
    macro_rules! checker {
        ($a:ident requires $($b:ident)|+) => {
            $(
                println!("{}", std::stringify!($b));
            )+
            let _ = std::stringify!($a);
        };
    }
    checker!(first requires second);
}
