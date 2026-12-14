// kind = "pass"
// stdout = "Some(Some(3))\nSome(None)\nSome(Some((4, 5)))\ndone\n"
// exit = 0
//
// TLDR: a doubly optional field is a field — in a struct, returned from a function,
// and holding a tuple payload — and every one of them prints the tag it holds.
//
// This is the shape a doubly optional field is spelled with, and the reason the
// type has to exist rather than be refused: `Option<Option<u8>>` in a struct is a
// tag beside a tag beside a byte, and the layout walk sizes it from the pointee row
// that names the inner option. The tuple payload is the third nesting of the same
// question — the payload's own layout is read, not assumed.
// ---
struct Doubly {
    field: Option<Option<u8>>,
}

fn make(present: bool) -> Option<Option<u8>> {
    if present { Some(Some(3)) } else { Some(None) }
}

fn main() {
    let d = Doubly { field: make(true) };
    println!("{:?}", d.field);
    println!("{:?}", make(false));
    let wrapped: Option<Option<(u8, u8)>> = Some(Some((4, 5)));
    println!("{:?}", wrapped);
    println!("done");
}
