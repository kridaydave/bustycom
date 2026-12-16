// kind = "pass"
// stdout = "digit 4 8\ntwo 42\ntotal 3\ntuple 3 3 4\nstruct 8 7\nsingle 'q'\nlet 6 5 6\nvariant 6\npayload 4\nelement 2 3\nword hi\n"
// exit = 0
//
// `@` in every position TBE-451 asks for and beside sub-patterns that are **not**
// parenthesised: a range (`d @ 1..=9`), a bare literal (`single @ 'q'`), a
// named-field struct (`q @ Pair { left, .. }`) and a text literal (`word @ "hi"`),
// with a tuple element (`(a @ 1..=2, b)`), an enum variant's payload (`Shape::Dot(v
// @ 3..=9)`) and an `Option` payload (`Some(n @ 1..=9)`) beside them, plus the
// parenthesised tuple (`whole @ (a, b)`) and a `let` head (`let nums @ (x, y)`).
//
// The point of the row is the breadth: a fix that answered `@` only for a
// parenthesised sub-pattern would refuse `d @ 1..=9`, `single @ 'q'`,
// `q @ Pair { left, .. }` and `word @ "hi"` and pass nothing here. And every line
// prints the name's own value, so a front end that read the `@` as `_` would print
// nothing at all.
// ---
struct Pair {
    left: i32,
    right: i32,
}

enum Shape {
    Dot(i32),
    Named { size: i32 },
}

fn grade(n: i32) -> i64 {
    match n {
        d @ 1..=9 => {
            println!("digit {} {}", d, d * 2);
            1
        }
        big @ 10..=99 => {
            println!("two {}", big);
            2
        }
        _ => 0,
    }
}

fn main() {
    let total = grade(4) + grade(42) + grade(0);
    println!("total {}", total);

    let pair = (3i32, 4i32);
    match pair {
        whole @ (a, b) => println!("tuple {} {} {}", whole.0, a, b),
    }

    let p = Pair { left: 7, right: 8 };
    match p {
        q @ Pair { left, .. } => println!("struct {} {}", q.right, left),
    }

    let letter = 'q';
    match letter {
        single @ 'q' => println!("single {:?}", single),
        other => println!("other {:?}", other),
    }

    let nums @ (x, y) = (5, 6);
    println!("let {} {} {}", nums.1, x, y);

    let shape = Shape::Dot(6);
    match shape {
        Shape::Dot(v @ 3..=9) => println!("variant {}", v),
        Shape::Dot(other) => println!("other {}", other),
        Shape::Named { size } => println!("named {}", size),
    }

    let opt = Some(4i32);
    match opt {
        Some(n @ 1..=9) => println!("payload {}", n),
        Some(big) => println!("big {}", big),
        None => println!("none"),
    }

    let d = (2i32, 3i32);
    match d {
        (a @ 1..=2, b) => println!("element {} {}", a, b),
        _ => println!("nope"),
    }

    let words = ["hi", "no"];
    match words[0] {
        word @ "hi" => println!("word {}", word),
        _ => println!("other"),
    }
}
