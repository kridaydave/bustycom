// kind = "pass"
// stdout = "unit\nunit\none\none\n"
// exit = 0
//
// The other side of the refutability question: a head that names an item and
// still covers every value the loop hands it. `for U in v` over a `Vec<U>`-shaped
// array is the unit struct against its own type, and `for One::A in w` is the one
// variant a single-variant enum has — rustc builds both, so a head that names an
// item must be judged against the item type rather than refused by its spelling.
// ---
struct U;
enum One {
    A,
}

fn main() {
    let v = [U, U];
    for U in v {
        println!("unit");
    }
    let w = [One::A, One::A];
    for One::A in w {
        println!("one");
    }
}
