// kind = "pass"
// stdout = "101 102 103 104\n1 2 3 seen 3\nempty 0 len 0\nbreak 0 8 9\n"
// exit = 0
//
// `for x in &mut a` over an array: rustc's item is `&mut i64` into the array
// itself, so the writes are the array's own and the four reads after the loop see
// them. `a.iter_mut()` is the same walk written as a method call, and it binds the
// element's address too — the counter the body keeps proves the walk visits every
// element once, in declaration order. An empty array `[u8; 0]` takes no turn, and a
// `break` after the write to `c[0]` leaves the elements it never reached alone.
// ---
fn main() {
    let mut a = [1i64, 2, 3, 4];
    for x in &mut a {
        *x = *x + 100;
    }
    println!("{} {} {} {}", a[0], a[1], a[2], a[3]);

    let mut b = [0u8; 3];
    let mut seen = 0u32;
    for x in b.iter_mut() {
        *x = seen as u8 + 1;
        seen = seen + 1;
    }
    println!("{} {} {} seen {}", b[0], b[1], b[2], seen);

    let mut e: [u8; 0] = [];
    let mut turns = 0;
    for x in &mut e {
        *x = 1;
        turns = turns + 1;
    }
    println!("empty {} len {}", turns, e.len());

    let mut c = [7i64, 8, 9];
    for x in c.iter_mut() {
        if *x == 8 {
            break;
        }
        *x = 0;
    }
    println!("break {} {} {}", c[0], c[1], c[2]);
}
