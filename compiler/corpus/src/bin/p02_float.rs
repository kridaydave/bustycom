// Float arithmetic, observed through comparison: every result is compared with
// the value it must have, and a branch prints a name only when it matches — so
// the output is the list of the arithmetic this build got right, and a wrong
// `f64`/`f32` result is a missing line. `println!` takes a float directly (float
// `Display`/`Debug` are supported, as `conformance/corpus/fmt/float_display.rs`
// pins), so the branches are the shape an arithmetic test is written in, not a
// way around a missing format.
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
