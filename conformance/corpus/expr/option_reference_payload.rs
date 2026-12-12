// kind = "pass"
// stdout = "7 true\n3 true\ntrue\n"
// exit = 0
// ---
// `Some(&x)` in a position nothing gives a type to. A reference payload is held
// as the `Option<&T>` shape — the tag beside the address rather than a payload
// word — which is the shape `Option<&str>` and `Split::next` already had; a
// tuple element and a return position hand a reference to `Some` with no
// expectation, and that is where the constructor used to ask for an element and
// give up. `clap_lex` builds `(&OsStr, Some(&OsStr))` exactly this way.
struct Point {
    x: i32,
}

fn pick(p: &Point) -> (i32, Option<&Point>) {
    (p.x, Some(p))
}

fn text(s: &str) -> (usize, Option<&str>) {
    (s.len(), Some(s))
}

fn main() {
    let p = Point { x: 7 };
    let (n, got) = pick(&p);
    println!("{} {:?}", n, got.is_some());
    let (len, text_got) = text("abc");
    println!("{} {}", len, text_got.is_some());
    let none: Option<&Point> = None;
    println!("{}", none.is_none());
}
