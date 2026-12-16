// kind = "pass"
// stdout = "40 >>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>>\n6 <ab-cd\n<ab-cd>\n"
// exit = 0
//
// An insert past the capacity is a growth first, and the growth is the one
// `push` already makes: double, never below eight, `realloc`, then the tail move.
// Forty inserts through a `&mut String` parameter walk an empty buffer up through
// every doubling, and the last two rows insert at a length this buffer reached by
// `push`, so a capacity an insert kept stale would leave the tail outside what the
// allocator gave it — which the printed text shows before anything else can.
// ---
fn add(s: &mut String) {
    s.insert(0, '>');
}

fn main() {
    let mut s = String::new();
    let mut i = 0;
    while i < 40 {
        add(&mut s);
        i += 1;
    }
    println!("{} {}", s.len(), s);
    let mut t = String::from("abc");
    t.push('d');
    let at = 2;
    t.insert(at, '-');
    t.insert(0, '<');
    println!("{} {}", t.len(), t);
    let tail = t.len();
    t.insert(tail, '>');
    println!("{}", t);
}
