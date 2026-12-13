// kind = "pass"
// stdout = "item 1\ndropE 1\nitem 2\ndropE 2\nitem 3\ndropE 3\ndropE 4\n"
// exit = 101
//
// The same panicking destructor in a by-value `for`: each turn's binding is released
// at the end of its turn, so `E(3)` panics on the turn that printed `item 3`, and
// what is left of the vector — `E(4)` — is released by the loop's own exit path,
// which starts from the count of elements the loop had already taken rather than
// from the front of the buffer. Each element appears once, in rustc's order.
//
// On master neither the turn's binding nor the tail was released, so the program
// printed its four `item` lines and exited 0.
// ---
struct E(u32);
impl Drop for E {
    fn drop(&mut self) {
        println!("dropE {}", self.0);
        if self.0 == 3 {
            panic!("destructor");
        }
    }
}
fn main() {
    let mut v: Vec<E> = Vec::new();
    v.push(E(1));
    v.push(E(2));
    v.push(E(3));
    v.push(E(4));
    for item in v {
        println!("item {}", item.0);
    }
    println!("after loop");
}
