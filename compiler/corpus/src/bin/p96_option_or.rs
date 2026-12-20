// `Option::or` — clap_builder's `self.long_version.as_deref().or(
// self.version.as_deref()).unwrap_or_default()` (`src/builder/command.rs:4895`).
// rustc's `impl<T> Option<T> { pub fn or(self, optb: Option<T>) -> Option<T> }`
// answers `self` when it is `Some` and `optb` otherwise, taking both by value.
//
// `optb` is a *value*, not a body: it is evaluated at the call whether or not the
// receiver is `Some`, which is the whole difference from `or_else`'s closure. A
// lowering that built `optb` only on the empty arm would print nothing where rustc
// runs its side effects — a silent wrong answer, so the two `side(..)` prints here
// are the pin.
//
// The shapes: an `Option<i32>` and an `Option<u8>`, the empty receiver (whose left
// side loses), the present receiver (whose right side loses and must be released),
// an `Option<&str>`, an `Option<String>` whose losing buffer is freed once, an
// `Option<&T>` of a struct (the niche'd `{ tag, address }`), a chain of three, and
// clap's own `as_deref().or(..).unwrap_or_default()` line.

struct Point {
    x: i32,
}

fn side(n: u32) -> Option<u32> {
    println!("side({n})");
    Some(n)
}

fn main() {
    // The present receiver wins; the argument is still evaluated.
    let a: Option<u32> = Some(1);
    println!("{}", a.or(side(2)).unwrap());

    // The empty receiver loses to the argument.
    let b: Option<u32> = None;
    println!("{}", b.or(side(3)).unwrap());

    // Both empty: the answer is empty.
    let c: Option<u8> = None;
    let d: Option<u8> = None;
    println!("{}", c.or(d).is_none());

    // `Option<&str>`: text with no destructor.
    let lo: Option<&str> = None;
    let hi: Option<&str> = Some("hi");
    println!("{}", lo.or(hi).unwrap_or("none"));

    // `Option<String>`: the losing buffer is released, not leaked or doubled.
    let keep: Option<String> = Some(String::from("keep"));
    let drop_me: Option<String> = Some(String::from("drop"));
    println!("{}", keep.or(drop_me).unwrap());
    let take: Option<String> = None;
    let give: Option<String> = Some(String::from("give"));
    println!("{}", take.or(give).unwrap());

    // `Option<&T>` of a struct: the niche'd option, selected whole.
    let p = Point { x: 7 };
    let r0: Option<&Point> = None;
    let r1: Option<&Point> = Some(&p);
    println!("{}", r0.or(r1).unwrap().x);
    println!("{}", r1.or(r0).unwrap().x);

    // A chain: the first present one wins.
    let n1: Option<String> = None;
    let n2: Option<String> = None;
    let n3: Option<String> = Some(String::from("third"));
    println!("{}", n1.or(n2).or(n3).unwrap());

    // clap's line: `as_deref()` gives `Option<&str>`, `or` picks one, the tail
    // answers `""` when both are empty.
    let long_v: Option<String> = None;
    let short_v: Option<String> = Some(String::from("1.2.3"));
    println!("[{}]", long_v.as_deref().or(short_v.as_deref()).unwrap_or_default());
    let long_v2: Option<String> = Some(String::from("9.9.9"));
    println!("[{}]", long_v2.as_deref().or(short_v.as_deref()).unwrap_or_default());
}
