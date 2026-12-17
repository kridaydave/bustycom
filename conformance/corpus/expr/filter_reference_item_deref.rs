// kind = "pass"
// stdout = "helloworld 10\n[1, 3]\n2\n1\ntrue\n"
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
// Each line is a different item shape: a `char` behind one reference, an `i32`
// behind two, a `&str` behind two (where the double deref reaches the text), and
// `find`, which declares `&Item` unconditionally and reads the same second layer.
// ---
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
}
