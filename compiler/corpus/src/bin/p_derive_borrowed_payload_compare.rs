// The four derives that compare, order and hash a payload they did not copy:
// `PartialEq`, `Ord`, `PartialOrd` and `Hash` over a variant's owning payload and
// over a field that is a container of containers. The refusals this program
// retires were both this build's own — "this build binds a payload through a
// reference by copying it, so only a copied type can be compared there" for a
// variant, and "this build walks one container at a time" for a nested field —
// and both were written against an expansion that copied the payload out of the
// borrow it was matched from. The walk reads it where it lies now.
//
// The variants are the shape of `clap_builder 4.6.10`'s `ParseResult` at
// `src/parser/parser.rs:1640` — a `String` payload and a `Vec` one. The nested
// field is the same family one rung down, `Vec<Vec<String>>`, and both operands
// are dropped where they were declared after the last comparison, so a walk that
// copied a buffer would free it twice rather than print.
//
// Two numbers are a `DefaultHasher` run over a value of each shape: the bytes a
// derived `Hash` writes, so rustc's own answer is the expectation.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum ParseResult {
    FlagSubCommand(String),
    Rows(Vec<String>),
    Grid(Vec<Vec<String>>),
    Empty,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Nested {
    rows: Vec<Vec<String>>,
}

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut state = DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn main() {
    let a = ParseResult::FlagSubCommand(String::from("ab"));
    let b = ParseResult::FlagSubCommand(String::from("ab"));
    let c = ParseResult::FlagSubCommand(String::from("abc"));
    let rows = ParseResult::Rows(vec![String::from("ab")]);
    let grid = ParseResult::Grid(vec![vec![String::from("ab")]]);
    println!("{} {} {} {}", a == b, a == c, a < c, rows == a);
    println!("{} {} {}", c < a, a < rows, grid == a);
    println!("{} {}", hash_of(&a) == hash_of(&b), hash_of(&a) == hash_of(&c));

    let left = Nested { rows: vec![vec![String::from("ab")], vec![]] };
    let right = Nested { rows: vec![vec![String::from("abc")], vec![]] };
    let shorter = Nested { rows: vec![vec![String::from("ab")]] };
    println!("{} {} {} {}", left == right, left < right, right < left, left < shorter);
    println!("{}", hash_of(&left) == hash_of(&shorter));

    let dropped = ParseResult::Grid(vec![vec![String::from("dropme")]]);
    let also = ParseResult::Grid(vec![vec![String::from("dropme")]]);
    let same = dropped == also;
    let ordered = dropped < also;
    println!("drop {} {}", same, ordered);
    let last = Nested { rows: vec![vec![String::from("dropme too")]] };
    println!("{}", last == left);
}
