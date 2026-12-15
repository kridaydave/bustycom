// kind = "error"
// code = "E0277"
//
// The negative beside the two rows above: `#[derive(Eq)]` with no `PartialEq`
// anywhere — neither derived nor written — has nothing to compare, and rustc
// refuses the impl with "can't compare `X` with `X`". The pair matters: the
// refusal has to survive dropping the derive-list guard, or accepting a written
// `PartialEq` would also accept its absence.
// ---
#[derive(Eq)]
struct X {
    v: u8,
}

fn main() {
    let x = X { v: 1 };
    let _ = x;
}
