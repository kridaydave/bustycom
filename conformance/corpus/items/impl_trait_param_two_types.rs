// kind = "pass"
// stdout = "[7]\n[seven]\n[<3>]\n12.5\nb:x\n"
// exit = 0
//
// `impl Trait` in argument position is an anonymous type parameter, so one
// function takes two different concrete types at two call sites — here an
// integer and a `&str` through one `render`, a `u8` beside an `f64` through one
// two-parameter `pair`, and a method's own `impl Display` parameter — and each
// call instantiates it on its own. The anonymous parameter is the caller's to
// fill and never a turbofish's to name, which is the refusal beside this case.
// ---
use std::fmt::Display;

struct Tag {
    n: i64,
}

impl Display for Tag {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "<{}>", self.n)
    }
}

fn render(value: impl Display) -> String {
    format!("[{}]", value)
}

fn pair(first: impl Display, second: impl Display) -> String {
    format!("{}{}", first, second)
}

struct Board {
    label: &'static str,
}

impl Board {
    fn note(&self, value: impl Display) -> String {
        format!("{}:{}", self.label, value)
    }
}

fn main() {
    println!("{}", render(7));
    println!("{}", render("seven"));
    println!("{}", render(Tag { n: 3 }));
    println!("{}", pair(1u8, 2.5f64));
    println!("{}", Board { label: "b" }.note('x'));
}
