// `Option<&T>::and_then` — clap_builder's
// `self.action.as_ref().and_then(|a| a.default_value_parser())`
// (`src/builder/arg.rs:4611`). The closure sees the reference the option holds,
// a `None` never runs it, and the answer is the option the closure handed back —
// including a reference answer, which keeps the niche'd shape.
struct Action {
    n: u32,
}

impl Action {
    fn parser(&self) -> Option<u32> {
        Some(self.n * 2)
    }
}

fn main() {
    let held = Action { n: 7 };
    let some: Option<&Action> = Some(&held);
    println!("{}", some.and_then(|a| a.parser()).unwrap_or(0));

    let none: Option<&Action> = None;
    println!("{}", none.and_then(|a| a.parser()).unwrap_or(0));

    // The closure's own answer may be an option of references.
    let back: Option<&Action> = Some(&held);
    println!("{}", back.and_then(|a| if a.n > 3 { Some(a) } else { None }).is_some());
}
