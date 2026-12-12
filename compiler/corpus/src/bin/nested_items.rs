// Items declared inside function bodies: a nested `fn`, a nested derived
// enum read through the char case predicates, a nested struct with its
// `impl`, and an enum declared in an inner block. Each definition is
// hoisted to the enclosing module and resolves there.
fn classify(c: char) -> i64 {
    #[derive(Clone, Copy, PartialEq)]
    enum WordMode {
        Boundary,
        Lowercase,
        Uppercase,
    }
    let mode = if c.is_lowercase() {
        WordMode::Lowercase
    } else if c.is_uppercase() {
        WordMode::Uppercase
    } else if c.is_alphanumeric() {
        WordMode::Boundary
    } else {
        WordMode::Boundary
    };
    let copy = mode;
    if copy == WordMode::Lowercase {
        match mode {
            WordMode::Boundary => 0,
            WordMode::Lowercase => 1,
            WordMode::Uppercase => 2,
        }
    } else {
        9
    }
}

fn blocky() -> i64 {
    struct Point {
        v: i64,
    }
    impl Point {
        fn doubled(&self) -> i64 {
            self.v * 2
        }
    }
    fn add_one(n: i64) -> i64 {
        n + 1
    }
    let p = Point { v: add_one(20) };
    let r = {
        enum Small {
            A,
            B,
        }
        let s = Small::B;
        match s {
            Small::A => 1,
            Small::B => 2,
        }
    };
    p.doubled() + r
}

fn main() {
    fn inner() -> i32 {
        1
    }
    println!("{}", inner());
    println!("{}", classify('a'));
    println!("{}", classify('A'));
    println!("{}", classify('5'));
    println!("{}", classify('_'));
    println!("{}", blocky());
}
