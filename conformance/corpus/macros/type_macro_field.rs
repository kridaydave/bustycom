// kind = "pass"
// stdout = "[#]attr\n"
// exit = 0
//
// A `macro_rules!` invoked in a **type** position: `Token![#]` written as a field
// type, which is how `syn` writes 158 of its own fields (`pound_token: Token![#]`
// and one per punctuator). rustc expands the arm and the field's type is what it
// writes; this build's type grammar carried the invocation as an opaque spelling
// and refused the field by name:
//
//     error[BUSTY002]: a field of `Attribute` `pound_token` is the type `Token ! [#]`, and that type is not implemented in this build
//
// The expansion runs per item inside the macro walk, so `Token!` resolves in the
// scope the item was written in — a definition in `mod token;` and a use in
// `mod attr;` are one mechanism this way and two the other way round.
//
// The printed line is the value, not a constant: the `impl` reads the field, so a
// build that expanded the type but laid out the wrong width or dropped the field
// fails the bytes rather than passing quietly.
// ---
pub struct Pound;

macro_rules! Token {
    [#] => {
        Pound
    };
}

pub struct Attribute {
    pub pound_token: Token![#],
    pub name: &'static str,
}

impl Attribute {
    fn render(&self) -> String {
        let _ = &self.pound_token;
        format!("[{}]{}", "#", self.name)
    }
}

fn main() {
    let attribute = Attribute { pound_token: Pound, name: "attr" };
    println!("{}", attribute.render());
}
