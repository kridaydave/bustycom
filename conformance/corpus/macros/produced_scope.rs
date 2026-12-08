// kind = "pass"
// stdout = "1 11 22 5 5\n"
// exit = 0
//
// What a macro writes is in the module and the expansion that wrote it. Two
// modules one expansion writes each call their own `pick`; the produced `f` calls
// the file's `m`, which the produced module's `m` must not answer; and a helper
// the expansion writes is in scope for the rest of that expansion. Items an
// expansion writes all carry the invocation's span, so a scope read from a span
// answers these four calls with one module and one definition.
// ---
macro_rules! m {
    () => {
        1
    };
}
macro_rules! write {
    () => {
        pub fn f() -> i64 {
            m!()
        }
        pub mod a {
            macro_rules! pick { () => { 11 } }
            pub fn f() -> i64 { pick!() }
        }
        pub mod b {
            macro_rules! pick { () => { 22 } }
            pub fn g() -> i64 { pick!() }
        }
        macro_rules! helper {
            () => {
                5
            };
        }
        pub fn h() -> i64 {
            helper!()
        }
        pub fn i() -> i64 {
            helper!()
        }
    };
}
write!();
fn main() {
    println!("{} {} {} {} {}", f(), a::f(), b::g(), h(), i());
}
