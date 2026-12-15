// kind = "refuse"
// code = "BUSTY002"
// phrase = "an `Option` of `Box<u32>`"
// stdout = "5\n"
// exit = 0
//
// An `Option` whose payload owns a block is still refused. `Option<Box<u32>>` was a
// refusal before a raw pointer became a sequence element and it is one after: the
// element rows a sequence may hold and the payload rows an `Option` may hold are two
// lists, and this case is the fence between them. A pointer's row is the pointer —
// one word, nothing released — while a `Box`'s is a block that a `Some`/`None` tag
// would have to release on one branch and not the other, which this build does not
// write.
//
// What the case pins is that widening elements did not widen payloads: `Vec<*const
// u8>` compiles in `vec/raw_ptr_element.rs`, and this program is refused by name at
// the `Option` rather than miscompiled into a leaked block or a double free.
// ---
fn main() {
    let o: Option<Box<u32>> = Some(Box::new(5));
    match o {
        Some(b) => println!("{}", *b),
        None => println!("none"),
    }
}
