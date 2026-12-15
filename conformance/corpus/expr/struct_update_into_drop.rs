// kind = "error"
// code = "E0509"
//
// A functional update moves the fields it does not write, so on a type with a
// `Drop` it leaves the destructor a hole to run on — rustc's E0509. The refusal
// is the rule, not the shape: a base whose remaining fields are all `Copy` is
// copied out of and compiles.
// ---
struct S {
    text: String,
    b: u8,
}

impl Drop for S {
    fn drop(&mut self) {
        println!("drop {}", self.b);
    }
}

fn main() {
    let s = S {
        text: String::from("x"),
        b: 1,
    };
    let t = S { b: 2, ..s };
    println!("{} {}", t.text, t.b);
}
