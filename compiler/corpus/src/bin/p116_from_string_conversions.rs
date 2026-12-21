//! `From` over the builtin text and sequence types: a `String`'s buffer moved
//! into a `Vec<u8>`, a `&str`'s bytes copied out of the slice, a `Vec` out of a
//! slice, and a `String` handed to a `Box<str>` — each written as the conversion
//! and as the constructor.

fn from_into(vector: Vec<u8>) -> usize {
    let text = String::from_utf8(vector).unwrap();
    let bytes: Vec<u8> = text.into();
    bytes.len()
}

fn main() {
    // `Vec<u8>: From<String>` — the three spellings of one conversion.
    let owned = String::from("abc");
    let moved: Vec<u8> = owned.into();
    println!("into {:?}", moved);
    let named = Vec::from(String::from("de"));
    println!("from {:?}", named);
    let qualified: Vec<u8> = From::from(String::from("f"));
    println!("qualified {:?}", qualified);
    println!("length {}", from_into(vec![104, 105, 106]));

    // `Vec<u8>: From<&str>` — the bytes copied out of the slice.
    let borrowed: Vec<u8> = Vec::from("gh");
    println!("borrowed {:?}", borrowed);
    let through: Vec<u8> = "ij".into();
    println!("through {:?}", through);

    // `Vec<T>: From<&[T]>`, which already answered `Vec::from`, now answers the
    // conversion spelling too.
    let values = [1u8, 2, 3];
    let slice: &[u8] = &values;
    let copied: Vec<u8> = slice.into();
    println!("copied {:?}", copied);
    let cloned: Vec<u8> = Vec::from(slice);
    println!("cloned {:?}", cloned);

    // `Box<str>: From<String>`.
    let boxed: Box<str> = String::from("kl").into();
    println!("boxed {}", boxed.len());
}
