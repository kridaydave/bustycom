// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// The same trait item in a higher-order position, where the type comes from the
// step rather than from a binding: `map`'s parameter is `FnMut(Self::Item) -> B`,
// so `Into::into` is read with `Self` as the item's `u8` and the trait's own
// argument as the step's output. Nothing names that output here — `collect` does,
// further along the chain — and the crate's single `From` impl for `u8` is what
// it is, which is the serde_json shape this unit exists for (`.map(Into::into)`
// in `FromStr for Number`).
//
// The printed sum is the conversions' work: two elements became two wrappers and
// the addresses were called, so a value that named the wrong function would print
// a different number, not the same one.
struct Wrapper(u64);

impl From<u8> for Wrapper {
    fn from(v: u8) -> Wrapper {
        Wrapper(v as u64)
    }
}

fn main() {
    let v: Vec<Wrapper> = [1u8, 2].into_iter().map(Into::into).collect();
    println!("{}", v[0].0 + v[1].0);
}
