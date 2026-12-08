// `Eq` is the marker a float cannot satisfy: `NaN != NaN`, so rustc refuses the
// derive with E0277 rather than claiming an equality it does not have.
#[derive(PartialEq, Eq)]
struct Sample {
    value: f64,
}

fn main() {
    let a = Sample { value: 1.5 };
    let b = Sample { value: 1.5 };
    println!("{}", a == b);
}
