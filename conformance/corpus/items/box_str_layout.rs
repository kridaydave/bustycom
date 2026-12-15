// kind = "pass"
// stdout = "16 16 16\n24\nhello 5\n"
// exit = 0
//
// `Box<str>` is two words — the block's address beside its byte length — and it is
// **not** either of the other two-word boxes: `Box<[u8]>` is the same pair but a
// different type (`&*b` of it is a `&[u8]`), and `Box<dyn Trait>` is an address
// beside a vtable. This case prints all three sizes so a fix that widened one into
// the others is visible.
//
// The 8-byte answer is what a one-word `Box<str>` prints, and it was live: a body
// annotation resolved `Box<str>` to a one-word box while `Box::from("…")` built the
// two-word one, so the correct declaration `let b: Box<str>` holding
// `Box::from("hello")` was `expected Box<str>, found Box<str>`. The second line is
// that same split seen as a layout: a struct holding one beside an `i64` is 24 bytes,
// not 16.
// ---
struct Holder {
    text: Box<str>,
    n: i64,
}

fn main() {
    println!(
        "{} {} {}",
        std::mem::size_of::<Box<str>>(),
        std::mem::size_of::<Box<[u8]>>(),
        std::mem::size_of::<Box<dyn std::fmt::Debug>>()
    );
    println!("{}", std::mem::size_of::<Holder>());
    let b: Box<str> = Box::from("hello");
    println!("{} {}", &*b, b.len());
}
