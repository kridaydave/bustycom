// kind = "pass"
// stdout = "4\n"
// exit = 0
//
// A `for` loop over an array by value moves its elements out, and rustc does that
// for an element that is not `Copy` — `[Point; 2]` walks by move, and `[String; 2]`
// does too. This case was a refusal: the loop named the surface and said the array
// arm would not move an element out. It is promoted in place rather than renamed,
// because the scoreboard counts it by name, so the file keeps its old name and now
// asks for rustc's own answer.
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
