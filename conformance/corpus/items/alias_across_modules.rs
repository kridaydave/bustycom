// kind = "pass"
// stdout = "1\n"
// exit = 0
// ---
// An alias declared in another module is the same name: `words::Words::new()` is
// `Vec::new()` and `words::Word::from(..)` is `String::from(..)`. The qualifier a
// path reaches is the module's *alias*, so the resolution has to follow it past
// the module boundary exactly as it follows a local one.
mod words {
    pub type Words = Vec<String>;
    pub type Word = String;
}

fn main() {
    let mut w: words::Words = words::Words::new();
    w.push(words::Word::from("a"));
    println!("{}", w.len());
}
