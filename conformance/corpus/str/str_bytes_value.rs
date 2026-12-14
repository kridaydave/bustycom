// kind = "pass"
// stdout = "97 195 169 \n3\n"
// exit = 0
//
// `core::str::Bytes` is the type `&str::bytes()` answers, and `proc-macro2`'s
// parser names it as a value: `src/parse.rs` writes
// `use core::str::{Bytes, CharIndices, Chars};` and `fn bytes(&self) -> Bytes<'a>`,
// so the wall was that import and not any call on the type.
//
// A byte reader never decodes, so a text's bytes are its bytes: the two-byte
// scalar `é` is handed back as its lead and continuation byte (195 and 169) and
// the count is the UTF-8 length of the text, 3, where a `chars()` walk would give
// 2. The type is named in a signature too, so the case pins the lifetime the
// declaration carries and not only the path.
// ---
use core::str::Bytes;

fn count<'a>(mut bytes: Bytes<'a>) -> usize {
    let mut n = 0usize;
    while let Some(_b) = bytes.next() {
        n += 1;
    }
    n
}

fn main() {
    let text = "aé";
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        print!("{} ", b);
    }
    print!("\n");
    println!("{}", count(text.bytes()));
}
