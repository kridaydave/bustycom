// kind = "refuse"
// code = "BUSTY002"
// phrase = "a width or precision on a `{:?}` of a composite value"
// stdout = "[     1,      2]\n"
// exit = 0
//
// The same spec through a `Vec`'s `{:?}`: rustc pads each element (`[     1,      2]`),
// one spec reaching every rendering inside the brackets. Refused by the sentence its
// `Option` neighbour carries too — the wall is the composite's, not the container's —
// and it is a separate file for the reason that neighbour states: one compile stops
// at the first refusable line, so a single file would pin one wall and claim two.
// ---
fn main() {
    println!("{:>6?}", vec![1, 2]);
}
