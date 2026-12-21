// kind = "pass"
// stdout = "false\n"
// exit = 0
//
// The same subject at another width: `i32`'s `PartialEq` is the same macro-written
// impl, absent from this build's rows for the same reason, and the qualified path
// walks the same wall. `i32` is here beside `u8` because a table keyed on one width
// would answer one and refuse the other.
// ---
fn main() {
    println!("{}", PartialEq::eq(&1i32, &2i32));
}
