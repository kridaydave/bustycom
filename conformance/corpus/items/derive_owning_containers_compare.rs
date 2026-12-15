// kind = "pass"
// stdout = "true false\nfalse\n"
// exit = 0
//
// `#[derive(PartialEq)]`/`Eq` over an owning `String` wherever the container puts
// it: a `Vec<String>` walked element by element after the length check, an
// `Option<String>` by its tag and then its payload, an array of text by its
// indices, and a tuple by its positions. Every one of these refused by name
// before, because the `String` leaf it recursed into had no comparison; a pair of
// containers and one element of each differing is the only shape that tells a
// walk from a `true`.
//
// The last line is the length check: a vector with one more element than the other
// must be unequal even though every shared index matches.
// ---
#[derive(PartialEq, Eq)]
struct Bag {
    texts: Vec<String>,
    first: Option<String>,
    pair: [String; 2],
    cell: (String, u64),
}

fn bag(word: &str, n: u64) -> Bag {
    Bag {
        texts: vec![String::from(word), String::from("z")],
        first: Some(String::from(word)),
        pair: [String::from(word), String::from("q")],
        cell: (String::from(word), n),
    }
}

fn main() {
    let a = bag("b", 1);
    let b = bag("b", 1);
    let c = bag("c", 1);
    println!("{} {}", a == b, a == c);
    let mut d = bag("b", 1);
    d.texts.push(String::from("extra"));
    println!("{}", a == d);
}
