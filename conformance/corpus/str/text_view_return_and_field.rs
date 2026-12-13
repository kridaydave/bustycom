// kind = "pass"
// stdout = "hi 2\nhi 2\n2\nabc\n"
// exit = 0
//
// A `&String` in a `&str` position is a view of the string's own two words —
// pointer and length — and a body that returns one and a struct field that takes
// one both coerce the same way a call argument does. Answering the value
// unchanged handed the caller a thin pointer where a fat one was wanted: the
// returned `&str` printed as the empty string (its length read as zero) and the
// field's length was the pointer's own bytes, which aborted the print.
// ---
fn view(s: &String) -> &str {
    s
}

fn take(t: &str) -> usize {
    t.len()
}

struct Named<'a> {
    name: &'a str,
}

fn main() {
    let s = String::from("hi");
    let v = view(&s);
    println!("{} {}", v, v.len());
    let w = Named { name: &s };
    println!("{} {}", w.name, w.name.len());
    println!("{}", take(&s));
    let owned = String::from("abc");
    let w2 = Named { name: &owned };
    println!("{}", w2.name);
}
