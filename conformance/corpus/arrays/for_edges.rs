// kind = "pass"
// stdout = "6\n0\n1\n2\n3\n"
// exit = 0
// ---
// An inclusive range that ends at its type's maximum, and a write to the loop
// variable that must not steer the loop.
fn main() {
    let mut count = 0;
    for i in 250u8..=255u8 {
        count = count + 1;
    }
    println!("{}", count);
    for mut i in 0..3 {
        println!("{}", i);
        i = 100;
    }
    let mut total = 0;
    for i in 3..=3 {
        total = total + i;
    }
    println!("{}", total);
}
