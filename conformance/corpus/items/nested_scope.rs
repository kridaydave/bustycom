// kind = "pass"
// stdout = "1\n100\n11\n"
// exit = 0
//
// The two halves of a nested item's scope, in one crate: a nested `helper`
// shadows a module-level `helper` of the same name inside the body that declares
// it and nowhere else, and a nested item still names the module's own items —
// `LOCAL` and `bump` are the enclosing module's, which is what the block's
// textual reach puts in scope.
// ---
fn helper() -> i64 {
    100
}

const LOCAL: i64 = 10;

fn bump(x: i64) -> i64 {
    x + 1
}

fn shadowed() -> i64 {
    fn helper() -> i64 {
        1
    }
    helper()
}

fn names_the_module() -> i64 {
    fn total() -> i64 {
        bump(LOCAL)
    }
    total()
}

fn main() {
    println!("{}", shadowed());
    println!("{}", helper());
    println!("{}", names_the_module());
}
