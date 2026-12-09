// kind = "pass"
// stdout = "kept true\ndropped false\nhead 41\nthen 7\nthen 9\nrest 2\n"
// exit = 0
//
// The chain a build script builds its command line out of: `Option::filter`
// keeps the payload or drops it, `into_iter` gives the 0-or-1 vector, `chain`
// takes a vector, an `Option` and an `iter::once`, and `next` hands back the head
// with the rest left in the vector behind it, in order.
// ---
fn main() {
    let kept: Option<i64> = Some(41);
    let kept = kept.filter(|n| *n > 0);
    println!("kept {}", kept.is_some());

    let dropped: Option<i64> = Some(-3);
    let dropped = dropped.filter(|n| *n > 0);
    println!("dropped {}", dropped.is_some());

    let mut tail: Vec<i64> = Vec::new();
    tail.push(7);
    let chained = kept.into_iter().chain(tail).chain(std::iter::once(9i64));
    let mut parts = chained;
    match parts.next() {
        Some(head) => println!("head {}", head),
        None => println!("head none"),
    }
    let mut rest = 0;
    for part in parts {
        println!("then {}", part);
        rest = rest + 1;
    }
    println!("rest {}", rest);
}
