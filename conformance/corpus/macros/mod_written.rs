// kind = "pass"
// stdout = "1 2\n"
// exit = 0
//
// A macro that writes a `mod` writes a module: its definition is in scope for the
// module's items only, so the file's `m` stays the one `main` calls. Expanding the
// written module at the caller's module leaks `inner::m` to the file.
// ---
macro_rules! write {
    () => {
        mod inner {
            macro_rules! m { () => { 2 } }
            pub fn f() -> i64 { m!() }
        }
    };
}
macro_rules! m { () => { 1 } }
write!();
fn main() {
    println!("{} {}", m!(), inner::f());
}
