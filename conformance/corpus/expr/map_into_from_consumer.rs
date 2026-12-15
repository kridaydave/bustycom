// kind = "pass"
// stdout = "7 a 3\n9 2 5\n"
// exit = 0
//
// ---
// `map(|x| x.into())` is what every Rust codebase writes to convert a sequence,
// and the only thing that says what `into` converts *to* is the collection the
// chain is collected into. So the consumer's element type is what the closure's
// body is checked against, and the answer has to come from there rather than from
// some default: this program converts the same shape three ways — `u8` to `u16`,
// `&str` to `String`, and `u16` to the declared `Wrap` — so a build that answered
// from a single reflexive `Into` would fail two of the three.
//
// The second line is the ordering check. A step written *after* the `map`
// (`take`, `rev`, `skip`, `copied`) hands the same item on, so the collection's
// demand has to travel down past it to the `map` that makes the item. A fix that
// only reached the adapter nearest the consumer would compile the first line and
// fail the second, which is why both are here.
struct Wrap {
    n: u64,
}

impl From<u16> for Wrap {
    fn from(v: u16) -> Wrap {
        Wrap { n: v as u64 }
    }
}

fn main() {
    let bytes: Vec<u8> = vec![7];
    let words = vec!["a", "b"];
    let units: Vec<u16> = vec![3];

    let narrow: Vec<u16> = bytes.into_iter().map(|x| x.into()).collect();
    let texts: Vec<String> = words.into_iter().map(|x| x.into()).collect();
    let wraps: Vec<Wrap> = units.into_iter().map(|x| x.into()).collect();
    println!("{} {} {}", narrow[0], texts[0], wraps[0].n);

    let named: Vec<u8> = vec![9, 8];
    let taken: Vec<u16> = named.into_iter().map(|x| x.into()).take(1).collect();
    let more: Vec<u8> = vec![4, 5];
    let counted: Vec<u16> = more.into_iter().map(|x| x.into()).collect();
    println!("{} {} {}", taken[0], counted.len(), counted[1]);
}
