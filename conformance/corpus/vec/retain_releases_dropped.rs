// kind = "pass"
// stdout = "drop a 1\ndrop c 3\ndrop e 5\nkept 2\n  b 2\n  d 4\ndone\ndrop b 2\ndrop d 4\n"
// exit = 0
//
// The element owns a buffer, so the walk is both a move and a release: `a`, `c`
// and `e` are released where they stand, in walk order, and the survivors are
// moved down over them — `b` and `d` keep one buffer each, released with the
// vector at the end of `main`. A release that ran twice would print its line
// twice or abort the run, and a survivor whose header was left where it was would
// print the wrong name.
// ---
struct D {
    name: String,
    n: i64,
}
impl Drop for D {
    fn drop(&mut self) {
        println!("drop {} {}", self.name.as_str(), self.n);
    }
}

fn show(tag: &str, v: &Vec<D>) {
    println!("{} {}", tag, v.len());
    for d in v {
        println!("  {} {}", d.name.as_str(), d.n);
    }
}

fn main() {
    let mut v: Vec<D> = Vec::new();
    v.push(D { name: String::from("a"), n: 1 });
    v.push(D { name: String::from("b"), n: 2 });
    v.push(D { name: String::from("c"), n: 3 });
    v.push(D { name: String::from("d"), n: 4 });
    v.push(D { name: String::from("e"), n: 5 });
    v.retain(|d| d.n % 2 == 0);
    show("kept", &v);
    println!("done");
}
