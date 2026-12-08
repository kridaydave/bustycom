// The builtin derives: `Clone`, `Copy`, `Debug`, `PartialEq`, `Eq`,
// `PartialOrd`, `Ord`, `Default` and `Hash` written by the compiler from the
// type's own shape. What is compared here is the *value* each one produces —
// `Debug`'s two shapes a zero-sized struct does not need, `==` over fields, `Ord`'s declaration order (the pair
// that differs only in the second field), a clone that copies, a `Copy` value
// used twice, and `Default`'s zero for each field type.

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
struct Version {
    major: u64,
    minor: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Op {
    Exact,
    Tilde,
    Caret,
}

#[derive(Clone, Debug, PartialEq)]
struct Pair(u64, bool);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Token {
    End,
    Word(u64),
    Span(u64, u64),
}

#[derive(Clone, Debug, Default)]
struct Blank {
    count: u64,
    ready: bool,
    name: String,
}

// `Default` covers the field types whose zero is not a literal: an empty `Vec`, an
// empty `String` and an empty `Option`. `Clone` walks each of them element by
// element, which `p43_derives_containers` exercises in full.
#[derive(Clone, Default)]
struct Owned {
    count: u64,
    name: String,
    tags: Vec<u64>,
    missing: Option<u64>,
}

fn main() {
    // `Debug`: a named struct, a tuple struct and a unit-shaped struct.
    println!("{:?}", Version { major: 1, minor: 2 });
    println!("{:?}", Pair(3, true));
    println!("{:?}", Token::End);
    println!("{:?}", Token::Word(7));
    println!("{:?}", Token::Span(1, 2));

    // `PartialEq`/`Eq`: field conjunction, and the variant first for an enum.
    let a = Version { major: 1, minor: 2 };
    let b = Version { major: 1, minor: 2 };
    let c = Version { major: 1, minor: 3 };
    println!("{} {} {}", a == b, a == c, a != c);
    println!("{}", Token::Word(2) == Token::Word(2));
    println!("{}", Token::Word(2) == Token::End);
    println!("{}", Token::Span(1, 2) == Token::Word(1));
    println!("{}", Pair(1, false) == Pair(1, false));

    // `Ord`/`PartialOrd`: lexicographic over declaration order. `b` and `c` differ
    // only in `minor`, so a derive that compared the wrong field would answer
    // wrongly here rather than equally.
    println!("{} {} {}", c > b, b < c, b < a);
    println!("{} {}", b <= a, c >= b);
    println!("{} {}", Op::Tilde < Op::Caret, Op::Caret < Op::Exact);
    println!("{}", Token::Span(0, 1) < Token::Span(0, 2));
    println!("{}", Token::Word(9) < Token::Span(0, 0));

    // `Clone`: a value that owns its buffer is copied, not shared.
    let original = Blank { count: 4, ready: true, name: String::from("tag") };
    let copy = original.clone();
    println!("{} {} {}", copy.count, copy.ready, copy.name);

    // `Copy`: the value is still usable after being handed to a call that takes it
    // by value, which is the one thing `Copy` buys.
    let op = Op::Exact;
    let taken = take(op);
    println!("{} {:?}", taken, op);

    // `Default`: every field's zero.
    let blank = Blank::default();
    println!("{} {} {}", blank.count, blank.ready, blank.name.len());
    let owned = Owned::default();
    println!("{} {} {} {}", owned.count, owned.name.len(), owned.tags.len(), owned.missing.is_none());
    let copied = owned.clone();
    println!("{} {} {}", copied.name.len(), copied.tags.len(), copied.missing.is_none());
}

fn take(op: Op) -> u64 {
    match op {
        Op::Exact => 1,
        Op::Tilde => 2,
        Op::Caret => 3,
    }
}
