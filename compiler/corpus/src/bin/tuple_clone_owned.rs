// A tuple's `Clone` is elementwise and **deep** — clap_builder's `Arg` derives
// `Clone` over `requires: Vec<(ArgPredicate, Id)>` (`src/builder/arg.rs:59`), whose
// second element wraps a string that can own a buffer. rustc's builtin impl per
// arity clones every member through its own `Clone`, so the copy owns a second
// buffer and the original still reads after it; a byte copy would be two owners of
// one. Every read below is of the *original* after its copy was taken.
#[derive(Clone)]
struct Id {
    name: String,
}

#[derive(Clone)]
enum Pred {
    Equals,
    Starts,
}

#[derive(Clone)]
struct Arg {
    requires: Vec<(Pred, Id)>,
    flag: bool,
}

fn main() {
    // A pair whose first element owns a buffer, read on both sides of the copy.
    let text = String::from("hello");
    let pair = (text, 1u8);
    let copy = pair.clone();
    println!("{} {} {}", pair.0, copy.0, copy.1);

    // A three-tuple clones through its own arity, and the original keeps both of
    // its strings.
    let three = (String::from("a"), String::from("b"), 3u32);
    let also = three.clone();
    println!("{} {} {} {} {}", three.0, also.0, also.1, also.2, three.1);

    // A container of owning tuples: the vector's clone reaches the tuple's.
    let v: Vec<(String, bool)> = vec![("x".to_string(), true), ("y".to_string(), false)];
    let w = v.clone();
    println!("{} {}", v.len(), w.len());

    // clap's own shape: a derived `Clone` over a vector of an enum-and-owning-id
    // tuple.
    let a = Arg { requires: vec![(Pred::Equals, Id { name: "n".to_string() })], flag: true };
    let b = a.clone();
    println!("{} {} {}", a.requires.len(), b.requires.len(), b.flag);
}
