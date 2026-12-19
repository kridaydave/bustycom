// kind = "pass"
// stdout = "7\n8\n"
// exit = 0
// notes = "`extern crate helper as h;` names a dependency under another name, and both spellings reach one function: `h::seven()` from the alias and `helper::seven()` from the extern prelude. The second line is a call through a nested module's own alias, so a binding that leaked out of that module would be the wrong answer this line fails"
//
// rustc accepts all three spellings of one crate — the prelude name, the root
// alias, and a module-scoped alias — and the count is what proves they are one
// crate rather than three functions that happen to agree.
// ---
extern crate helper as h;

mod nested {
    extern crate helper as inner_alias;

    pub fn through_alias() -> u8 {
        inner_alias::seven() + 1
    }
}

fn main() {
    println!("{}", h::seven());
    println!("{}", nested::through_alias());
}
