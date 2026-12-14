// kind = "pass"
// stdout = "middle len=4\n  10\n  15\n  20\n  30\nfront len=5\n  5\n  10\n  15\n  20\n  30\nend len=6\n  5\n  10\n  15\n  20\n  30\n  35\ntaken 15\nafter remove len=5\n  5\n  10\n  20\n  30\n  35\nlast 35\nafter tail len=4\n  5\n  10\n  20\n  30\n"
// exit = 0
//
// `insert` and `remove` move the elements between them: an insert at `i` shifts
// everything from `i` on up one slot and writes the value where `i` was, a remove
// takes the element at `i` out, hands it back and shifts the tail down over the
// hole. The bounds are the caller-visible difference — `insert` accepts the length
// itself as an append, `remove` does not — and both leave the length right, which
// is what `show` reads after every step.
// ---
fn show(tag: &str, v: &Vec<i64>) {
    println!("{} len={}", tag, v.len());
    for x in v {
        println!("  {}", x);
    }
}

fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(10);
    v.push(20);
    v.push(30);
    v.insert(1, 15);
    show("middle", &v);
    v.insert(0, 5);
    show("front", &v);
    v.insert(5, 35);
    show("end", &v);
    let taken = v.remove(2);
    println!("taken {}", taken);
    show("after remove", &v);
    let last = v.remove(v.len() - 1);
    println!("last {}", last);
    show("after tail", &v);
}
