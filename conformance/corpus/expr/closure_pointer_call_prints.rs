// kind = "pass"
// stdout = "doubled saw 1\nincremented saw 3\n4\n2\n"
// exit = 0
//
// A closure that captures nothing coerces into a function pointer, in an
// annotated binding and written in place at a parameter. The coercion is worth
// nothing if the pointer does not call the closure's own body, so both callbacks
// print from inside and the answer they return is printed beside them.
// ---
fn take(f: fn(i32) -> i32, x: i32) -> i32 {
    f(x)
}

fn main() {
    let doubled: fn(i32) -> i32 = |x| {
        println!("doubled saw {}", x);
        x * 2
    };
    let answer = take(doubled, 1);
    println!(
        "{}",
        take(
            |x| {
                println!("incremented saw {}", x);
                x + 1
            },
            3,
        )
    );
    println!("{}", answer);
}
