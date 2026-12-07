// Float arithmetic, observed through comparison: this build formats integers in
// `println!` and refuses a float argument by name, so a float's value is read
// the way a test reads it — by a branch it has to take.
fn main() {
    let a: f64 = 1.5;
    let b: f64 = 0.25;
    if a + b == 1.75 {
        println!("add");
    } else {
        println!("add wrong");
    }
    if a - b == 1.25 {
        println!("sub");
    }
    if a * b == 0.375 {
        println!("mul");
    }
    if a / b == 6.0 {
        println!("div");
    }
    if a % b == 0.0 {
        println!("rem {}", 1);
    } else {
        println!("rem {}", 2);
    }
    if -a == -1.5 {
        println!("neg");
    }
    let c: f32 = 2.5;
    if c * 4.0 == 10.0 {
        println!("f32 mul");
    }
    if c < 3.0 && c > 2.0 {
        println!("f32 range");
    }
    let big: f64 = 1e10;
    if big / 1e10 == 1.0 {
        println!("scale");
    }
}
