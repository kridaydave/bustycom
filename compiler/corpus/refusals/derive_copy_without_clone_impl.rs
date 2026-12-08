// `Copy` requires `Clone`: rustc refuses the `Copy` impl alone with E0277, and so does
// this build's registration pass.
struct Tag {
    value: u64,
}

impl Copy for Tag {}

fn main() {
    let tag = Tag { value: 1 };
    println!("{}", tag.value);
}
