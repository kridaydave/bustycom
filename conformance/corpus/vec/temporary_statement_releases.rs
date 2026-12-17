// kind = "pass"
// stdout = "dropD 1\ndropD 2\nafter vec\ndropD 3\ndropD 4\nafter calls\ndropD 5\ndropD 6\nafter block\ndropD 7\nafter wildcard\ndropD 8\ndropD 9\nafter field tag 1\nbound len 2\nkept len 1\nend\ndropD 12\ndropD 10\ndropD 11\n"
// exit = 0
//
// A vector in statement position is a temporary, and a temporary is released at
// the end of its own statement: `vec![D(1), D(2)];` drops both elements before
// `after vec` prints, a call that returns a `Vec` (`empty()`, `built()`) drops
// what it built there, a block whose value nothing reads drops at the block's
// closing brace, `let _ = vec![D(7)];` drops at the end of that statement, and a
// `Vec` field named by a statement (`h.items;`) is moved out and released.
//
// On master every one of those released nothing: the statement's temporary was
// dropped with a bare `Drop`, and a `String` or a `Vec` owns a buffer that only
// `DropVec` frees, so the elements stayed logically alive in a buffer nothing
// walked. The drops above (`dropD 1` through `dropD 9`, then 12, 10, 11) were
// absent, and the whole program was a silent leak of nine elements rather than a
// wrong answer — which is why no case had caught it.
//
// The last three lines are the other half of the rule: a *bound* temporary is not
// a statement's. `bound` and `kept` print their lengths between `after field`
// and `end`, and their elements go when `main` returns, newest binding first —
// releasing them at the statement `let` would be as wrong as never releasing
// them.
// ---
struct D(u32);

impl Drop for D {
    fn drop(&mut self) {
        println!("dropD {}", self.0);
    }
}

struct Holder {
    items: Vec<D>,
    tag: u8,
}

fn empty() -> Vec<D> {
    Vec::new()
}

fn built() -> Vec<D> {
    vec![D(3), D(4)]
}

fn main() {
    vec![D(1), D(2)];
    println!("after vec");
    empty();
    built();
    println!("after calls");
    {
        vec![D(5), D(6)];
    }
    println!("after block");
    let _ = vec![D(7)];
    println!("after wildcard");
    let h = Holder { items: vec![D(8), D(9)], tag: 1 };
    h.items;
    println!("after field tag {}", h.tag);
    let bound = vec![D(10), D(11)];
    println!("bound len {}", bound.len());
    let kept = vec![D(12)];
    println!("kept len {}", kept.len());
    println!("end");
}
