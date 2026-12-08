// kind = "pass"
// stdout = "3 4\n"
// exit = 0
//
// A `macro_rules!` an expansion writes is in scope for the code after it in the
// module that wrote it, as a written one is: rustc's scope is textual, so the
// definition is not confined to the expansion.
// ---
macro_rules! m {
    () => {
        macro_rules! helper {
            () => {
                3
            };
        }
    };
}
mod a {
    macro_rules! m2 {
        () => {
            macro_rules! deep {
                () => {
                    4
                };
            }
        };
    }
    m2!();
    pub fn f() -> i64 {
        deep!()
    }
}
m!();
fn main() {
    println!("{} {}", helper!(), a::f());
}
