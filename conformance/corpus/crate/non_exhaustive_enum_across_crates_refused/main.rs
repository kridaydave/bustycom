// kind = "error"
// code = "E0004"
//
// A `match` over a dependency's `#[non_exhaustive]` enum needs a wildcard arm: the
// declaring crate may grow a variant this crate has never seen, so no list of the
// variants it carries today is exhaustive. rustc answers `E0004`.
//
// The `enum` record carried its variants and its discriminants and nothing that
// said the list is open, so this match compiled here and read the tag.
// ---
fn main() {
    let s = helper::Shape::Circle;
    let n = match s {
        helper::Shape::Circle => 1,
        helper::Shape::Square => 2,
    };
    println!("{}", n);
}
