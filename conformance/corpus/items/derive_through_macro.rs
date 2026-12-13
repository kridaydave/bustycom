// kind = "pass"
// stdout = "Made { x: 5 }\n"
// exit = 0
//
// A `#[derive]` whose item does not exist until a macro answers: the pass that
// expands derives therefore has to run over what the expander wrote, not over
// what the file said. The compiler decides whether it has any derive to expand
// from the item tree it holds at that moment, so a crate whose only derive
// arrives through `declare!()` is the case where a fast path taken too early
// would leave `Made` with no `Debug`.
// ---
macro_rules! declare {
    () => {
        #[derive(Debug)]
        struct Made { x: i32 }
    };
}

declare!();

fn main() {
    println!("{:?}", Made { x: 5 });
}
