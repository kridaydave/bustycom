// kind = "error"
// code = "E0364"
//
// A `pub(crate) use` of a private function written in the module that declares it:
// the import can see the function, so this is the widening rule (`E0364`), and it
// is not only `pub` that widens — any visibility above the item's does.
// ---
mod a {
    fn hidden() -> i32 {
        1
    }

    pub(crate) use self::hidden as g;
}

fn main() {
    println!("{}", a::g());
}
