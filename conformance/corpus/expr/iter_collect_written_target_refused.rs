// kind = "error"
// code = "E0277"
//
// `collect::<Vec<u32>>()` written on a chain of `char` items: the turbofish names a
// collection the items cannot build, so rustc refuses with E0277 — "a value of type
// `Vec<u32>` cannot be built from an iterator over elements of type `char`".
//
// This case exists because the turbofish used to be *dropped* on an iterator
// method call: the chain asked nothing of the written type and answered a
// `Vec<char>`, so this program compiled into a collection rustc never builds and
// nothing downstream could see it. A written target is a demand, and a demand that
// cannot be met is a refusal.
// ---
fn main() {
    let v = "abc".chars().collect::<Vec<u32>>();
    println!("{}", v.len());
}
