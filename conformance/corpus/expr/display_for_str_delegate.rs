// kind = "pass"
// stdout = "end<reset>\n"
// exit = 0
//
// A `Display` body that hands the formatter a `&str`'s `.fmt(f)` delegates to
// `core::fmt`'s own `impl Display for str`. An opacity-returning helper
// (`render_reset() -> impl Display`) settles to `&str`, and `&str` autoderefs to
// `str` for the method — the path `impl Hash for str` already serves. The modelled
// `core::fmt` floor carried `Display for char`, `Arguments` and `Error` but not
// `Display for str`, so the call had no impl to reach. Anstyle's `Style::fmt` writes
// it (`style.rs:415`, `self.render_reset().fmt(f)`).
// ---
fn render_reset() -> impl core::fmt::Display + Copy {
    "<reset>"
}

struct Style;

impl core::fmt::Display for Style {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        render_reset().fmt(f)
    }
}

fn main() {
    println!("end{}", Style);
}
