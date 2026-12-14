// kind = "pass"
// stdout = "[hi]\n"
// exit = 0
//
// A trait imported by a `use` written inside a function body is in scope for
// method dispatch throughout that body, which is what rustc's block `use` hoisting
// means. `use core::fmt::Display as _;` at the top of `fmt` binds no name a program
// can spell, so this build's block-local name tables could not answer for it and
// method lookup saw only the module's traits — `render().fmt(f)` was `E0599`. An
// anstyle `Display` body writes this line (`style.rs:111`, `self.effects.render().fmt(f)`).
// ---
fn render() -> impl core::fmt::Display + Copy {
    "hi"
}

struct W;

impl core::fmt::Display for W {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        use core::fmt::Display as _;
        render().fmt(f)?;
        Ok(())
    }
}

fn main() {
    println!("[{}]", W);
}
