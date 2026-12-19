// `Option::expect`'s message as a value rather than a literal — clap_builder's
// `self.get_num_args().expect(INTERNAL_ERROR_MSG).min_values()`
// (`src/builder/arg.rs:4349`), where the message is a `pub(crate) const &str`.
// The text `expect` prints is the value the name holds, so a `const`, a `static`
// and a path to either are all a message: the rule reads through the name to the
// text instead of asking for a literal's span.
mod words {
    pub const LOUD: &str = "a const in another module";
    pub static QUIET: &str = "a static in another module";
    // A constant whose initialiser is another constant is the text that one
    // holds, read in the module that declared it.
    pub const ALIAS: &str = LOUD;
}

const TEXT: &str = "a const";
static PLAIN: &str = "a static";
const LOCAL_ALIAS: &str = TEXT;

fn main() {
    let o: Option<u32> = Some(7);
    println!("{} {}", o.expect("a literal"), o.expect(TEXT));
    println!("{} {}", o.expect(PLAIN), o.expect(words::LOUD));
    println!("{} {}", o.expect(words::QUIET), o.expect(LOCAL_ALIAS));

    // `Option<&T>`'s own `expect`: the message reads the same way, and the payload
    // is the address the option held.
    let n: u32 = 5;
    let r: Option<&u32> = Some(&n);
    println!("{} {}", r.expect(TEXT), r.expect(words::ALIAS).to_string().len());
}
