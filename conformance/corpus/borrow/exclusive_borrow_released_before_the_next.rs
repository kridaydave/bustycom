// kind = "pass"
// stdout = "2\n"
// exit = 0
//
// A loan released where its region ends. `&mut m` is taken in a block of its own, so
// the first loan is dead at the `}` and the second `&mut m` is the only one live —
// the shape `let d = &mut m; *d = 5; let e = &mut m;` takes one step further
// (`sequential_exclusive_borrows_of_one_place.rs`), and the one a rule that counts
// loans rather than regions takes with it.
// ---
fn main() {
    let mut m = 1u8;
    {
        let d = &mut m;
        *d = 1;
    }
    let e = &mut m;
    *e = 2;
    println!("{}", m);
}
