// kind = "pass"
// stdout = "true true\nSome(\"xyz\")\n3\n3 3\n"
// exit = 0
//
// The other side of the move rule: an `Option` whose payload copies is read as
// often as the program likes, and a binding that has not given its value away is
// still `is_some`/`{:?}`/`if let` before the one call that does take it. A rule
// that marked every `Option` moved would refuse both, and rustc accepts them.
// ---
fn main() {
    let o: Option<String> = Some(String::from("xyz"));
    println!("{} {}", o.is_some(), o.is_some());
    println!("{:?}", o);
    if let Some(s) = o {
        println!("{}", s.len());
    }
    let n: Option<i32> = Some(3);
    println!("{} {}", n.unwrap(), n.unwrap());
}
