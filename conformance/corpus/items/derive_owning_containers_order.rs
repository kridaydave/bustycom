// kind = "pass"
// stdout = "true false true\ntrue false\ntrue true false\ntrue false true\n"
// exit = 0
//
// The order of the same containers over owning text: a `Vec<String>` is
// lexicographic — elements until one differs, and the buffer that ran out first is
// the lesser (`["ab"] < ["abc"]`) — an `Option<String>` puts `None` before every
// `Some` (line two), an array of text compares by index, and the tuple's text is
// read before its number.
//
// Line four is the length rule once more, on the container rather than the
// element: `["ab"] < ["ab", "x"]`, and the longer one is the greater even though
// every shared element agrees.
// ---
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Rows {
    texts: Vec<String>,
    first: Option<String>,
    pair: [String; 2],
}

fn rows(items: &[&str], first: Option<&str>, pair: [&str; 2]) -> Rows {
    let mut texts: Vec<String> = Vec::new();
    let mut i = 0;
    while i < items.len() {
        texts.push(String::from(items[i]));
        i = i + 1;
    }
    Rows {
        texts,
        first: match first { Some(w) => Some(String::from(w)), None => None },
        pair: [String::from(pair[0]), String::from(pair[1])],
    }
}

fn main() {
    let a = rows(&["ab"], Some("m"), ["p", "q"]);
    let b = rows(&["abc"], Some("m"), ["p", "q"]);
    let c = rows(&["ab"], Some("n"), ["p", "q"]);
    let d = rows(&["ab"], None, ["p", "q"]);
    println!("{} {} {}", a < b, b < a, a == a);
    println!("{} {}", d < a, a < d);
    let e = rows(&["ab"], Some("m"), ["p", "r"]);
    println!("{} {} {}", a < c, a < e, e < a);
    let short = rows(&["ab"], Some("m"), ["p", "q"]);
    let long = rows(&["ab", "x"], Some("m"), ["p", "q"]);
    println!("{} {} {}", short < long, long < short, long > short);
}
