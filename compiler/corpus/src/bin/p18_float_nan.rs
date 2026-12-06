// A `NaN` is equal to nothing, itself included: `!=` is not the negation of an
// ordered comparison, and this program prints the same lines under rustc. The
// zero divisor comes from a call so the quotient is a run-time value.
fn zero() -> f64 {
    0.0
}

fn half(x: f64) -> f64 {
    x / 2.0
}

fn main() {
    let nan = zero() / zero();
    let one = 1.0;
    if nan != nan {
        println!("nan != nan");
    } else {
        println!("nan == nan");
    }
    if nan == nan {
        println!("nan == nan");
    } else {
        println!("nan != nan");
    }
    if one != one {
        println!("one != one");
    } else {
        println!("one == one");
    }
    if nan < one || nan > one {
        println!("nan orders against one");
    } else {
        println!("nan orders against nothing");
    }
    let same = one == half(2.0);
    if same {
        println!("half(2.0) == 1.0");
    }
}
