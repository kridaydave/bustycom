// kind = "pass"
// stdout = "helloworld 10\n[3, 4]\n3\n"
// exit = 0
//
// ---
// TLDR: `filter` hands its predicate the item through a borrow, so an
// unannotated `|c| *c != ' '` is a `&char` and the dereference is ordinary code.
//
// rustc's `filter<P: FnMut(&Self::Item) -> bool>` declares the borrow; this build
// declared the item itself, so an unannotated parameter was inferred as the `char`
// and the `*c` everyone writes was `E0614: type char cannot be dereferenced` — on
// the most ordinary chain there is, `"hello world".chars().filter(|c| *c != ' ')`.
// `find`, a few arms away in the same file, already declared `reference_to(item)`,
// so two rules had been disagreeing about one shape inside one crate.
//
// An item that is *already* a reference keeps its own declaration: rustc writes
// `&&Item` there, and a parameter of that type cannot read a field here yet — this
// build's field place walk reads one reference layer, so `filter(|a| a.required)`
// over a slice of structs would be `E0609` on the `&&Arg`. That gap is its own unit
// (it moves `find` too, which declares `&Item` unconditionally) and
// `expr/iter_chain_borrowed_element.rs` is the row that holds the by-value
// declaration until it lands. `iter_item_reference.rs` carries the reference item.
//
// The declared-parameter control is `expr/chain_closure_takes_reference.rs`
// (`filter(|n: &u16| *n % 2 == 1)`) with its by-value pair
// `chain_closure_takes_value.rs`: those rows declare the thing whose inference was
// wrong, so neither of them can see this.
fn main() {
    let text: String = "hello world".chars().filter(|c| *c != ' ').collect();
    println!("{} {}", text, text.len());

    let v = vec![1, 2, 3, 4];
    let big: Vec<i32> = v.iter().map(|x| *x).filter(|n| *n > 2).collect();
    println!("{:?}", big);

    let found = v.iter().find(|n| **n == 3);
    println!("{}", *found.unwrap());
}
