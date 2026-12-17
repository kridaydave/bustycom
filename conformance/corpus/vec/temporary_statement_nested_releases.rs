// kind = "pass"
// stdout = "dropD a\ndropD b\ndropD c\nafter nested\ndropD m\nafter arm\ndropD t\nturn 0\ndropD t\nturn 1\ndropD r\nafter pair right 1\nend\ndropD l\n"
// exit = 0
//
// A statement's vector temporary releases what its elements own, not only the
// buffer: `vec![vec![D("a"), D("b")], vec![D("c")]];` walks two inner vectors and
// drops all three elements before `after nested`, and the same statement inside a
// `match` arm and inside a `for` body drops once per run.
//
// `p.right;` is a field named by a statement: the field is moved out of the
// struct and released at the statement's end (`dropD r` before `after pair
// right`), while `p.left` stays the struct's and goes when `main` returns.
//
// On master none of these ran. A statement-position temporary was released by a
// bare `Drop`, which for a `Vec` frees neither the buffer nor the elements in it,
// so a nested vector leaked its inner buffers as well as the elements. The nested
// case is the one that says the release is the element glue's walk and not just
// one `free`.
// ---
struct D(&'static str);

impl Drop for D {
    fn drop(&mut self) {
        println!("dropD {}", self.0);
    }
}

struct Pair {
    left: Vec<D>,
    right: Vec<D>,
}

fn main() {
    vec![vec![D("a"), D("b")], vec![D("c")]];
    println!("after nested");
    match 1 {
        _ => {
            vec![D("m")];
        }
    }
    println!("after arm");
    for turn in 0..2 {
        vec![D("t")];
        println!("turn {}", turn);
    }
    let p = Pair { left: vec![D("l")], right: vec![D("r")] };
    p.right;
    println!("after pair right {}", p.left.len());
    println!("end");
}
