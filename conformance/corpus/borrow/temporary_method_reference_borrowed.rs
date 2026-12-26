// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
//
// `let error = &styles.get_error();` borrows the reference a method answered;
// the reference temporary lives for the binding's block, and its type is a thin
// reference to the two-word reference, as clap_builder's error formatter uses.
struct S {
    x: i32,
}

impl S {
    fn get(&self) -> &i32 {
        &self.x
    }
}

fn main() {
    let s = S { x: 1 };
    let r = &s.get();
    println!("{}", r);
}
