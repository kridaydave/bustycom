// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// ---
// A `#[cfg]` on a statement block inside a macro's expansion is judged against
// the crate's own cfg set: the dead twin is dropped, not checked.
macro_rules! make {
    () => {
        fn f() -> i64 {
            let n = {
                #[cfg(not(feature = "ap"))]
                { 1i64 }
                #[cfg(feature = "ap")]
                { 2i64 }
            };
            n
        }
    };
}
make!();
fn main() { println!("{}", f()); }
