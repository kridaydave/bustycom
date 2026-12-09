// A lifetime is a generic parameter this build accepts and erases: `struct
// Borrowed<'a>` is one type here whether the field writes `&'a str` or `&str`, an
// `impl<'a>` block names the same parameter, a `where 'a: 'b` predicate and a
// `for<'a>` binder decide nothing, and a derive on the type expands with an empty
// generics list because erasure left none.
//
// rustc compiles all of this to the same output; what it does not share is the
// acceptance of a *missing* lifetime, which the README names as a divergence.
#[derive(Clone, Debug, PartialEq)]
struct Borrowed<'a> {
    label: &'a str,
    count: i32,
}

impl<'a> Borrowed<'a> {
    fn total(&self) -> i32 {
        self.count + self.label.len() as i32
    }
}

fn longest<'a, 'b: 'a>(first: &'a str, second: &'b str) -> usize {
    if first.len() > second.len() {
        first.len()
    } else {
        second.len()
    }
}

fn apply<F>(f: F) -> usize
where
    F: for<'a> Fn(&'a str) -> usize,
{
    f("abcd")
}

fn main() {
    let one = Borrowed { label: "abc", count: 4 };
    let two = one.clone();
    println!("{} {}", one.total(), one == two);
    println!("{:?}", one);
    println!("{}", longest("ab", "abcde"));
    println!("{}", apply(|s| s.len()));
}
