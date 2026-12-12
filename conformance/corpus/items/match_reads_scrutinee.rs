// kind = "pass"
// stdout = "wild\nafter wild\na wild\nafter enum\nnamed\ndropD 4\nafter named\ndropE\ndropD 3\ndropD 1\n"
// exit = 0
//
// A `match` on a named local whose arms only read it leaves the value where it is,
// so the scope that owns the local drops it, in that scope's order. One binding by
// value, as in a named-wildcard arm, does take the value over, and then the arm's
// own end drops it, ahead of the scope's other values.
//
// On master the read-only matches lost all three drops: `lower_match` lowered the
// scrutinee with the whole-value read, which clears the binding's drop flag (a
// whole-value use is a move), then handed the arms a copy that no arm bound, so
// `d`, `e` and the payload inside it were never released and the crate printed the
// three labels with no `dropD 1`, `dropE` or `dropD 3` after them. The layer that
// decides the value is dropped at all is `busty-mir`: codegen only emits the glue
// the body asks for, and the body had stopped asking.
// ---
struct D(u32);
impl Drop for D { fn drop(&mut self) { println!("dropD {}", self.0); } }
enum E { A(D), B }
impl Drop for E { fn drop(&mut self) { println!("dropE"); } }
fn main() {
    let d = D(1);
    match d { _ => println!("wild") }
    println!("after wild");
    let e = E::A(D(3));
    match e { E::A(_) => println!("a wild"), E::B => println!("b") }
    println!("after enum");
    let f = D(4);
    match f { _x => println!("named") }
    println!("after named");
}
