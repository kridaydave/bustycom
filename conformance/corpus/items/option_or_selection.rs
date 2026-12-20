// kind = "pass"
// stdout = "side(2)\n1\nside(3)\n3\ntrue\nhi\nkeep\ngive\n7\n7\nthird\n[1.2.3]\n[9.9.9]\n"
// exit = 0
//
// `Option::or` — clap_builder's `self.long_version.as_deref().or(
// self.version.as_deref()).unwrap_or_default()` (`src/builder/command.rs:4895`).
// rustc's `impl<T> Option<T> { pub fn or(self, optb: Option<T>) -> Option<T> }`
// answers `self` when it is `Some` and `optb` otherwise, taking both by value.
//
// `optb` is a *value*: it is evaluated at the call whether or not the receiver is
// `Some`, so `side(2)`/`side(3)` print on both paths — the whole difference from
// `or_else`'s closure. A lowering that built `optb` only on the empty arm would
// print neither, which is a silent wrong answer and is what the two `side` lines
// pin.
//
// The shapes: an `Option<u8>` and an `Option<i32>` with each receiver side winning,
// an `Option<&str>`, an `Option<String>` whose losing buffer is freed once (its
// answer is the winning `String`, the loser released), an `Option<&T>` of a struct
// (the niche'd `{ tag, address }`), a chain of three, and clap's own line where
// `as_deref()` gives `Option<&str>` and the tail answers `""` when both are empty.
// The negative — two different element types — is `errors/option_or_mismatched_element.rs`.
// ---
struct Point {
    x: i32,
}

fn side(n: u32) -> Option<u32> {
    println!("side({n})");
    Some(n)
}

fn main() {
    let a: Option<u32> = Some(1);
    println!("{}", a.or(side(2)).unwrap());

    let b: Option<u32> = None;
    println!("{}", b.or(side(3)).unwrap());

    let c: Option<u8> = None;
    let d: Option<u8> = None;
    println!("{}", c.or(d).is_none());

    let lo: Option<&str> = None;
    let hi: Option<&str> = Some("hi");
    println!("{}", lo.or(hi).unwrap_or("none"));

    let keep: Option<String> = Some(String::from("keep"));
    let drop_me: Option<String> = Some(String::from("drop"));
    println!("{}", keep.or(drop_me).unwrap());
    let take: Option<String> = None;
    let give: Option<String> = Some(String::from("give"));
    println!("{}", take.or(give).unwrap());

    let p = Point { x: 7 };
    let r0: Option<&Point> = None;
    let r1: Option<&Point> = Some(&p);
    println!("{}", r0.or(r1).unwrap().x);
    println!("{}", r1.or(r0).unwrap().x);

    let n1: Option<String> = None;
    let n2: Option<String> = None;
    let n3: Option<String> = Some(String::from("third"));
    println!("{}", n1.or(n2).or(n3).unwrap());

    let long_v: Option<String> = None;
    let short_v: Option<String> = Some(String::from("1.2.3"));
    println!("[{}]", long_v.as_deref().or(short_v.as_deref()).unwrap_or_default());
    let long_v2: Option<String> = Some(String::from("9.9.9"));
    println!("[{}]", long_v2.as_deref().or(short_v.as_deref()).unwrap_or_default());
}
