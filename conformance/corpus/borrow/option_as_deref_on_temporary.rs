// kind = "pass"
// stdout = "true\n"
// exit = 0
// ---
//
// `as_deref()` on an `Option` temporary in a call argument: the option lives
// through the enclosing call, so the deref view it answers is valid there.
// clap_builder's `try_help(..., get_help_flag(cmd).as_deref())` is this shape.
struct C {
    s: String,
}

impl std::ops::Deref for C {
    type Target = str;

    fn deref(&self) -> &str {
        self.s.as_str()
    }
}

fn make() -> Option<C> {
    Some(C { s: String::from("ok") })
}

fn take(x: Option<&str>) -> bool {
    x.is_some()
}

fn main() {
    println!("{}", take(make().as_deref()));
}
