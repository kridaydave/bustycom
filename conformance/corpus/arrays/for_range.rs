// kind = "pass"
// stdout = "6\n1\n3\n0\n1\n"
// exit = 0
// ---
// `for` over a half-open and a closed range, with `break` and `continue`.
fn main() {
    let mut sum = 0;
    for i in 0..4 {
        sum = sum + i;
    }
    println!("{}", sum);
    for i in 1..=3 {
        if i == 2 {
            continue;
        }
        println!("{}", i);
    }
    for i in 0..100 {
        if i == 2 {
            break;
        }
        println!("{}", i);
    }
}
