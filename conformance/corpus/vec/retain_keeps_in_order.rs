// kind = "pass"
// stdout = "evens 3\n  2\n  4\n  6\nnone 0\nall 2\n  8\n  10\nsome 1\n  8\n"
// exit = 0
//
// `retain` asks the predicate about every element in order and keeps the ones it
// answers `true` for, closing them up behind the walk. `all` is the path with no
// release at all, `none` is the path where every element goes and the length ends
// at zero, and `some` is the mixed one: 8 is kept without moving, 10 is released
// where it stands and nothing follows it.
// ---
fn show(tag: &str, v: &Vec<i64>) {
    println!("{} {}", tag, v.len());
    for x in v {
        println!("  {}", x);
    }
}

fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    v.push(4);
    v.push(5);
    v.push(6);
    v.retain(|x| *x % 2 == 0);
    show("evens", &v);
    v.retain(|x| *x > 100);
    show("none", &v);
    v.push(8);
    v.push(10);
    v.retain(|x| *x > 0);
    show("all", &v);
    v.push(12);
    v.retain(|x| *x < 9);
    show("some", &v);
}
