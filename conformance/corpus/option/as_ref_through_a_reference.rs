// kind = "pass"
// stdout = "Some(3)\nSome(3)\ntrue\nx\nfallback\n"
// exit = 0
//
// `as_ref` on an `Option` that is a field of a **reference value** rather than of
// a place. `held(&h).leaf.o` is the field of a reference a call answered, and
// `(&h).leaf.o` is the field of a borrow: either way the storage belongs to the
// caller and outlives the statement, so the payload's address is read through the
// reference's own word instead of being refused as a temporary's borrow.
//
// anyhow writes the shape as `this.deref().backtrace.as_ref()`
// (`src/error.rs:972`), where `deref` answers `&Self`, and then `.expect("…")` on
// whichever option that `or_else` chain produced — the `expect` half of this case
// is `Option::expect` on both the owning `Option<T>` and the niche'd
// `Option<&T>`.
// ---
struct Leaf {
    o: Option<i64>,
}

struct Held {
    leaf: Leaf,
}

fn held(h: &Held) -> &Held {
    h
}

fn main() {
    let h = Held { leaf: Leaf { o: Some(3) } };
    let a = held(&h).leaf.o.as_ref();
    println!("{:?}", a);
    let b = (&h).leaf.o.as_ref();
    println!("{:?}", b);
    let c: Option<i64> = None;
    println!("{}", c.is_none());
    let d: Option<&str> = Some("x");
    println!("{}", d.expect("missing"));
    let e: Option<&str> = None;
    let f = e.or_else(|| Some("fallback"));
    println!("{}", f.expect("still missing"));
}
