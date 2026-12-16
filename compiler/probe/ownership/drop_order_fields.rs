// Drop order: locals in reverse declaration order, struct fields in declaration order.
struct Marker {
    label: &'static str,
}
impl Drop for Marker {
    fn drop(&mut self) {
        println!("drop {}", self.label);
    }
}
struct Pair {
    first: Marker,
    second: Marker,
}
fn main() {
    let outer = Marker { label: "outer" };
    {
        let _inner = Marker { label: "inner" };
        println!("inner scope");
    }
    let pair = Pair {
        first: Marker { label: "first" },
        second: Marker { label: "second" },
    };
    drop(pair);
    println!("after pair, before {}", outer.label);
}
