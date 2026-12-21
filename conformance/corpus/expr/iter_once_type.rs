// kind = "pass"
// stdout = "next Some(7)\nspent None\ncount 1\ncollect 1 5\nfor 9\nowned text\nhint (1, Some(1))\nchain 2 12\nmap 1 14\nclone 1\nfallback 1\n"
// exit = 0
//
// `iter::once` is rustc's `Once<T>`, not a sequence of one: `next` hands the value
// and then `None`, `size_hint` is `(1, Some(1))` before that call and `(0, Some(0))`
// after it, and the value a consumer gathers is the one item. The five shapes here
// are the ones `quote` reaches — a `next`, a `count`, a `collect`, a `for` loop and
// a `chain` beside another walk — plus the `Clone` rustc derives, the `Once<T>`
// the type itself is written as, and an unsuffixed element, which is rustc's
// integer fallback settling at `i32` rather than a type this build cannot read.
// ---
fn main() {
    let mut one = core::iter::once(7i64);
    println!("next {:?}", one.next());
    println!("spent {:?}", one.next());
    println!("count {}", core::iter::once(3i64).count());
    let gathered: Vec<i64> = core::iter::once(5i64).collect();
    println!("collect {} {}", gathered.len(), gathered[0]);
    let mut total = 0;
    for value in core::iter::once(9i64) {
        total = total + value;
    }
    println!("for {}", total);
    let held: std::iter::Once<String> = std::iter::once(String::from("text"));
    let mut held = held;
    match held.next() {
        Some(text) => println!("owned {}", text),
        None => println!("owned none"),
    }
    println!("hint {:?}", core::iter::once(1u8).size_hint());
    let two: Vec<i64> = core::iter::once(11i64).chain(core::iter::once(12i64)).collect();
    println!("chain {} {}", two.len(), two[1]);
    let walked: Vec<i64> = core::iter::once(13i64).map(|n| n + 1).collect();
    println!("map {} {}", walked.len(), walked[0]);
    println!("clone {}", core::iter::once(15i64).clone().count());
    println!("fallback {}", core::iter::once(7).count());
}
