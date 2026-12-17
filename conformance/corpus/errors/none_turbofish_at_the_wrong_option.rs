// kind = "error"
// code = "E0308"
//
// `None::<u8>` where an `Option<String>` is expected: the written payload is the
// value's type, so the mismatch is rustc's E0308 between two options rather than a
// name this build cannot find. A refusal under BUSTY002 read as "the surface is
// missing", which was not what the program did.
// ---
fn main() {
    let x: Option<String> = None::<u8>;
    println!("{}", x.is_none());
}
