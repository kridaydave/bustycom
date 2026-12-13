// kind = "refuse"
// stdout = "4\n"
// exit = 0
// code = "BUSTY002"
//
// A `for` loop over an array by value moves its elements out, and rustc does that
// for an element that is not `Copy` — `[Point; 2]` walks by move, and `[String; 2]`
// does too. This build walks an array by value only where the element is `Copy`, so
// each is refused by name at the head of the loop rather than copied, which would
// be a second owner of a heap buffer.
// ---
struct P {
    a: u32,
    b: u32,
}

fn main() {
    let a = [P { a: 1, b: 2 }, P { a: 3, b: 4 }];
    let mut total = 0;
    for p in a {
        total += p.a;
    }
    println!("{}", total);
}
