// kind = "pass"
// stdout = "1\n"
// exit = 0
//
// `cloned` over a sequence whose element owns a buffer. rustc's item is
// `&String` and its `cloned` makes one more `String`; this build used to answer
// the item by copying its header, which would have handed the loop a second owner
// of the same buffer, and refused it by name instead.
//
// **Promoted from `refuse`**: the step is now the item's own `Clone` —
// rustc's own body is `map(|x| x.clone())` — so the program runs and prints
// what rustc prints. The name stays `_refused` because a case is promoted in
// place and never renamed.
// ---
fn main() {
    let v: Vec<String> = vec![String::from("a")];
    println!("{}", v.iter().cloned().count());
}
