// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `&q.v.last().unwrap().x`: the match scrutinee is a field of a reference
// returned by a call, borrowed through the reference rather than as a temporary.
// syn writes `&path.segments.last().unwrap().arguments` in a match scrutinee.
// ---
struct P { x: u8 }
struct Q { v: Vec<P> }

fn main() {
    let q = Q { v: vec![P { x: 7 }] };
    let r: &u8 = &q.v.last().unwrap().x;
    println!("{}", *r);
}
