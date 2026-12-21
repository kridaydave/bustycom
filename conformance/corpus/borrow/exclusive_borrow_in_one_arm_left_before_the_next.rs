// kind = "pass"
// stdout = "arm0 4\narm1 14\n14\n"
// exit = 0
//
// One `&mut m` in each arm of a `match`, each written through and printed inside its
// own arm. The arms are alternatives: only one runs, and its loan ends with the arm,
// so neither is live where the other's borrow is taken.
// ---
fn main() {
    let mut m = 3u8;
    for k in 0..2 {
        match k {
            0 => {
                let d = &mut m;
                *d += 1;
                println!("arm0 {}", d);
            }
            _ => {
                let e = &mut m;
                *e += 10;
                println!("arm1 {}", e);
            }
        }
    }
    println!("{}", m);
}
