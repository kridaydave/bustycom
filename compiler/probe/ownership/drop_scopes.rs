// Destructor order from scopes alone: inner first, then locals in reverse order.
struct Marker {
    label: &'static str,
}
impl Drop for Marker {
    fn drop(&mut self) {
        println!("drop {}", self.label);
    }
}
fn main() {
    let outer = Marker { label: "outer" };
    {
        let _inner = Marker { label: "inner" };
        println!("inner scope");
    }
    let second = Marker { label: "second" };
    println!("before end {} {}", outer.label, second.label);
}
