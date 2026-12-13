// kind = "pass"
// stdout = "7 9 8\n"
// exit = 0
// notes = "`#[macro_export]` is crate-root macro scope, not textual scope: a call at the crate root above the definition, and `crate::name!` from a module written above it, both reach it"
//
// A plain `macro_rules!` is in scope only after the definition that writes it —
// `macro_before_definition` pins that. `#[macro_export]` puts the name in the
// crate root's macro namespace instead, and rustc resolves a call there wherever
// it is written, including above the definition and from a module declared above
// it through `crate::`.
// ---
mod deep {
    pub fn f() -> i32 {
        crate::loud!(1)
    }
}

fn early() -> i32 {
    loud!(0)
}

fn main() {
    println!("{} {} {}", early(), crate::loud!(2), deep::f());
}

#[macro_export]
macro_rules! loud {
    ($e:expr) => { $e + 7 };
}
