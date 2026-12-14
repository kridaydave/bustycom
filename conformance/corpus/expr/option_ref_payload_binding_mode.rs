// kind = "pass"
// stdout = "3\n3\ndone\n"
// exit = 0
//
// TLDR: the binding mode itself, with no allocator in the way — `Some(t)` over a
// borrow gives `t: &String`, so a `&String` annotation accepts it.
//
// Every other row in this family proves the binding mode by the exit code, because
// copying a payload that owns nothing visible is harmless. This one names the type:
// rustc binds by reference (its default binding mode for a reference scrutinee), so
// annotating `r` as `&String` from `t` is a copy of one pointer word. Bound by
// value, `t` was a `String` header and the same line was `E0308 mismatched types:
// expected &String, found String` — a program rustc accepts that did not compile
// at all.
// ---
fn main() {
    let s: Option<String> = Some(String::from("ada"));
    match &s {
        Some(t) => {
            let r: &String = t;
            println!("{}", r.len());
            println!("{}", r.len());
        }
        None => println!("none"),
    }
    println!("done");
}
