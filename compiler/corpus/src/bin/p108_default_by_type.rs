// `Default::default` keyed on the resolved **type**: `Vec::default()` has capacity
// zero, `Option::default()` is `None`, `String::default()` is empty — the emptiness
// is what makes the answer rustc's, not merely a value that compiles. A container's
// `Default` is its `new`; the type decides, so the imported, aliased and short-path
// spellings are one resolution.
fn main() {
    let v: Vec<u8> = Vec::default();
    let o: Option<u8> = Option::default();
    let s: String = String::default();
    println!("{} {:?} {}", v.capacity(), o, s.is_empty());
    let v2: Vec<u8> = Default::default();
    println!("{}", v2.len());
}
