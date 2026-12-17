// kind = "pass"
// stdout = "turn 1\nturn 2\nturn 3\nafter 10 20 30\nempty 0 0\nbreak 0 5 6\n"
// exit = 0
//
// `for x in &mut v`: the item is `&mut i64` — the element's own address in the
// vector's buffer — so `*x = *x * 10` writes where `v[i]` reads afterwards. The
// read after the loop is the point of the case: a loop that bound a copy would
// print the turns and then `1 2 3`, which is the failure the by-name refusal this
// case replaces was standing in front of. An empty vector runs no turn and writes
// nothing, and a `break` leaves the elements after it untouched while the ones
// before it keep their writes.
// ---
fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    for x in &mut v {
        println!("turn {}", *x);
        *x = *x * 10;
    }
    print!("after");
    for i in 0..v.len() {
        print!(" {}", v[i]);
    }
    println!("");

    let mut empty: Vec<i64> = Vec::new();
    let mut turns = 0;
    for x in &mut empty {
        *x = 7;
        turns = turns + 1;
    }
    println!("empty {} {}", turns, empty.len());

    let mut late: Vec<i64> = Vec::new();
    late.push(4);
    late.push(5);
    late.push(6);
    for x in &mut late {
        if *x == 5 {
            break;
        }
        *x = 0;
    }
    println!("break {} {} {}", late[0], late[1], late[2]);
}
