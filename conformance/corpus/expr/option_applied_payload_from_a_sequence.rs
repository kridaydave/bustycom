// kind = "pass"
// stdout = "10 9 7 3\n"
// exit = 0
//
// The same mechanism reached from a sequence: `v.get(i)` answers an `Option` typed
// from the `Vec`'s element parameter — `Option<&Ring<usize>>` — and `pop` answers the
// element itself, `Option<Ring<usize>>`. Neither has an `Option` of an applied
// payload to build until the element's instantiation is settled, and a `map` over the
// borrow has to answer the applied type rather than the reference it was handed.
//
// Two shapes, one per line: the field projected out of a payload mapped through a
// borrow, and the whole payload kept and projected afterwards, so a payload that lost
// its argument prints a different number here rather than the same one.
// ---
struct Ring<T> {
    start: T,
    end: T,
}

fn main() {
    let mut v: Vec<Ring<usize>> = Vec::new();
    v.push(Ring { start: 1, end: 2 });
    v.push(Ring { start: 9, end: 10 });

    let second = v.get(1).map(|r| r.end);
    let copied = v.get(1).map(|r| Ring {
        start: r.start,
        end: r.end,
    });
    let last = v.pop();
    let kept = last.map(|r| r);
    let from_borrow = v.get(0).map(|r| r.start + 6);

    println!(
        "{} {} {} {}",
        second.unwrap_or(0),
        kept.map(|r| r.start).unwrap_or(0),
        from_borrow.unwrap_or(0),
        copied.map(|r| r.end).unwrap_or(0) - 7
    );
}
