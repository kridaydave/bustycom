// `Copy` requires `Clone`: rustc's E0277 for the missing bound, reported at the
// derive that asked for the marker alone.
#[derive(Copy)]
struct Tag {
    value: u64,
}

fn main() {
    let tag = Tag { value: 1 };
    let other = tag;
    println!("{} {}", tag.value, other.value);
}
