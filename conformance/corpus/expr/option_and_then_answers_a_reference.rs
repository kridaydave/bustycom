// kind = "pass"
// stdout = "0\n7\n0\ntrue\n7\nfalse\nSome(42)\nNone\n"
// exit = 0
//
// `and_then` over a function that answers `Option<&T>`. rustc's adapter is
// `self.and_then(f)` with `U` free, so the answer being the niche'd option —
// `{ i1, pointer }` rather than a tag beside a value — is the option the call is.
// `csv 1.4.0` writes exactly this at `src/byte_record.rs:683`,
// `i.checked_sub(1).and_then(|i| self.ends.get(i))`, which stops the crate.
//
// This build read the closure's answer only as `Option<payload>` and refused
// `Option<&usize>` by name, while the `OptRef` receiver's own `and_then` arm one
// screen down already read both spellings. The answer is now the same question in
// both arms: an `Option` or the `OptRef` row, whichever the body settled to.
//
// The last two rows are the arms that must keep working: an answer that is a
// plain `Option<usize>` (`Some(i * 42)`) goes through the same path, and a None
// answer is still None.
// ---
struct Ends {
    ends: Vec<usize>,
}

impl Ends {
    fn start(&self, i: usize) -> usize {
        match i.checked_sub(1).and_then(|i| self.ends.get(i)) {
            None => 0,
            Some(&start) => start,
        }
    }

    fn previous(&self, i: usize) -> Option<usize> {
        i.checked_sub(1).and_then(|i| self.ends.get(i)).copied()
    }

    fn span(&self, i: usize) -> usize {
        let slot = i.checked_sub(1).and_then(|i| self.ends.get(i));
        slot.map(|n| *n).unwrap_or(0)
    }
}

fn main() {
    let e = Ends { ends: vec![3usize, 7, 9] };
    println!("{}", e.start(0));
    println!("{}", e.start(2));
    println!("{}", e.start(9));
    println!("{}", e.previous(1).is_some());
    println!("{}", e.span(2));
    let one = 1usize;
    let none = one.checked_sub(1).and_then(|i| if i == 0 { None } else { Some(i) });
    println!("{}", none.is_some());
    let widened = one.checked_sub(0).and_then(|i| Some(i * 42));
    println!("{:?}", widened);
    let chained = one.checked_sub(1).and_then(|i| i.checked_sub(1));
    println!("{:?}", chained);
}
