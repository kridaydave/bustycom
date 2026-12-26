// kind = "pass"
// stdout = "flag\n"
// exit = 0
// ---
//
// `ToString::to_string` named as a function value over a `Display` type. The
// blanket `impl<T: Display + ?Sized> ToString for T` makes the trait bound hold,
// and the impl's generic method is instantiated at the position's `&Arg` call
// site: `arg.map(ToString::to_string)` is how clap_builder converts an optional
// argument for an error message.
use std::string::ToString;

struct Arg {
    name: &'static str,
}

impl std::fmt::Display for Arg {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(self.name)
    }
}

fn main() {
    let a = Arg { name: "flag" };
    let v: Option<&Arg> = Some(&a);
    let s = v.map(ToString::to_string).unwrap_or_else(|| "...".to_owned());
    println!("{}", s);
}
