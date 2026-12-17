// kind = "pass"
// stdout = "helloworld 10\n[1, 3]\n2\n1\ntrue\n22 33\n"
// exit = 0
//
// `filter`'s predicate takes the item **by reference**, so over a sequence whose
// item is already a reference the parameter rustc declares is `&&Item`. This
// build declared the item itself in that case — `&i32`, not `&&i32` — so the
// ordinary `filter(|x| **x % 2 == 1)` was `E0614: type i32 cannot be
// dereferenced` on a program rustc compiles.
//
// Declaring `&&Item` is what makes the second dereference legal, and the field
// autoderef in the place walk is what keeps `|a| a.required` — the shape
// `expr/iter_chain_borrowed_element.rs` carries — ordinary code through the same
// parameter: rustc peels a reference layer until the type declares the field, and
// so does this now.
//
// The last line is the read that shipped a silent wrong answer once and closed
// the hole: a written `&&T` **parameter** reading a field at a **non-zero**
// offset. A module that names the struct only through the reference's pointee row
// and does not declare it answers `a` for every field, and both reads on that
// line answer a different one. Every other line reads at offset zero or through a
// local, where a place that lost its projections still prints the right bytes.
// ---
struct Trip {
    a: i64,
    b: i64,
    c: i64,
}

fn b_of(pp: &&Trip) -> i64 {
    pp.b
}

fn c_of(pp: &&Trip) -> i64 {
    pp.c
}

fn main() {
    let text: String = "hello world".chars().filter(|c| *c != ' ').collect();
    println!("{} {}", text, text.len());
    let v = vec![1, 2, 3, 4];
    let odd: Vec<i32> = v.iter().filter(|x| **x % 2 == 1).map(|x| *x).collect();
    println!("{:?}", odd);
    let evens = v.iter().filter(|x| **x % 2 == 0).count();
    println!("{}", evens);
    let words = vec!["ab", "c", "def"];
    let long = words.iter().filter(|w| **w == "c").count();
    println!("{}", long);
    println!("{}", v.iter().find(|n| **n > 2).is_some());
    let t = Trip { a: 11, b: 22, c: 33 };
    let q: &Trip = &t;
    println!("{} {}", b_of(&q), c_of(&q));
}
