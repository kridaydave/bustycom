// kind = "pass"
// stdout = "true false true false\nfalse false\ntrue false\nfalse true false\nfalse true\ntrue false\nfalse true false\nDone(\"ab\")\ntrue false\n"
// exit = 0
//
// The four derives that compare, order and hash a payload they do not copy:
// `PartialEq`, `Ord`, `PartialOrd` and `Hash` over a variant's owning payload and
// over a field whose element is itself a container. Both refusals were this
// build's own — "this build binds a payload through a reference by copying it, so
// only a copied type can be compared there" for a variant, and "this build walks
// one container at a time" for a nested field — and both were written against an
// expansion that copied the payload out of the borrow it was matched from.
//
// `Parse` is the shape of `clap_builder 4.6.10`'s `ParseResult` at
// `src/parser/parser.rs:1640` — `#[derive(Debug, PartialEq, Clone)] enum` with a
// `String` payload and a `Vec` one — reduced so the derive is the only thing the
// compiler has to answer. The crate itself stops earlier today, at `use
// std::any::Any` in `src/parser/matches/arg_matches.rs:2`, which is a gap in this
// build's std floor and not a derive. `Nested` is the same family one rung down:
// `Vec<Vec<String>>`, whose walk now borrows each row before stepping into it,
// because `&v[i][j]` is a borrow of an index of an index and this build refuses
// that while `&v[i]` on a row is a borrow of a row.
//
// The last two lines compare two operands that are then dropped where they were
// declared, so a walk that copied a buffer would free it twice rather than print
// — valgrind answers 54 allocs and 54 frees on this program, and the printed hash
// is the bytes a derived `Hash` writes, so rustc's own answer is the expectation.
// ---
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Clone)]
enum Parse {
    Done(String),
    Rows(Vec<String>),
    Empty,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Nested {
    rows: Vec<Vec<String>>,
}

#[derive(PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Held {
    opt: Option<Vec<String>>,
    boxed: Box<String>,
}

fn hash_of<T: Hash>(value: &T) -> u64 {
    let mut state = DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}

fn main() {
    let a = Parse::Done(String::from("ab"));
    let b = Parse::Done(String::from("ab"));
    let c = Parse::Done(String::from("abc"));
    let r = Parse::Rows(vec![String::from("ab")]);
    println!("{} {} {} {}", a == b, a == c, a < c, c < a);
    println!("{} {}", a == r, r == a);
    println!("{} {}", hash_of(&a) == hash_of(&b), hash_of(&a) == hash_of(&c));

    let left = Nested { rows: vec![vec![String::from("ab")], vec![]] };
    let right = Nested { rows: vec![vec![String::from("abc")], vec![]] };
    let shorter = Nested { rows: vec![vec![String::from("ab")]] };
    println!("{} {} {}", left == right, left < right, right < left);
    println!("{} {}", left < shorter, shorter < left);
    println!("{} {}", hash_of(&left) == hash_of(&left), hash_of(&left) == hash_of(&right));

    let h1 = Held { opt: Some(vec![String::from("x")]), boxed: Box::new(String::from("a")) };
    let h2 = Held { opt: None, boxed: Box::new(String::from("b")) };
    println!("{} {} {}", h1 == h2, h2 < h1, hash_of(&h1) == hash_of(&h2));
    println!("{:?}", a);

    let dropped = Nested { rows: vec![vec![String::from("dropme")]] };
    let other = Nested { rows: vec![vec![String::from("dropme")]] };
    println!("{} {}", dropped == other, dropped < other);
}
