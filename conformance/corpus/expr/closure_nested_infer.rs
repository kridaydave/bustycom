// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// A closure written inside a closure is a body one level down, and its types are
// written in the same variable space as its grandparent's: the creating body
// finalises it too, so a use site inside the outer body that pins the inner
// closure's return type reaches the inner shim.
// ---
fn main() {
    let outer = || {
        let inner = || 5;
        let x: i64 = inner();
        x
    };
    println!("{}", outer());
}
