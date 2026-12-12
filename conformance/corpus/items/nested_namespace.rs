// kind = "pass"
// stdout = "112\n"
// exit = 0
//
// A block's item is scoped by name *and* namespace, exactly as a module's is: a
// nested `fn Thing` answers `Thing()` while the module's `struct Thing` still
// answers the type position `let t: Thing`, and a nested `struct helper` answers
// `helper { … }` while the module's `fn helper` still answers `helper()`.
// ---
struct Thing {
    v: i64,
}

fn helper() -> i64 {
    100
}

fn f() -> i64 {
    fn Thing() -> i64 {
        3
    }
    struct helper {
        v: i64,
    }
    let t: Thing = Thing { v: 4 };
    Thing() + t.v + helper { v: 5 }.v + helper()
}

fn main() {
    println!("{}", f());
}
