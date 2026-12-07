// kind = "error"
// code = "E0255"
//
// A `pub use` whose name the same module already declares: the name conflict is
// rustc's first error, and the widening it would also cause comes second.
// ---
mod m {
    pub(crate) fn h() -> i32 {
        1
    }

    pub use self::h;
}

fn main() {
    println!("{}", m::h());
}
