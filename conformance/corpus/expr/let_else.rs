// kind = "pass"
// stdout = "2\n1\nhead 4\nempty\n"
// exit = 0
//
// A refutable `let` with `else`: `Some(top)` out of `Vec::pop` in a `loop`, whose
// `else` breaks — so the binding runs twice and the `else` ends the loop — and a
// slice pattern `[first, ..]` whose `else` prints and returns from a function that
// returns `()`.
// ---
fn show(s: &[i64]) {
    let [first, ..] = s else {
        println!("empty");
        return;
    };
    println!("head {first}");
}

fn main() {
    let mut stack: Vec<i64> = Vec::new();
    stack.push(1);
    stack.push(2);
    loop {
        let Some(top) = stack.pop() else { break; };
        println!("{top}");
    }
    let data = [4i64, 5, 6];
    show(&data[..]);
    show(&data[..0]);
}
