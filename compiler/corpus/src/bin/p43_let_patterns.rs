// A `let` whose left side destructures, written inside a `macro_rules!`
// transcriber: an array pattern, a named-field struct pattern, a struct pattern
// with `..`, a struct-variant pattern in a `match` the same transcriber writes,
// and a `let`-`else` whose `else` block diverges. Every name the transcriber
// binds — an annotated `let name: i64 = …` included — is a def-site name, so the
// caller's `a`, `name`, `tag`, `v` and `x` keep their own values.
macro_rules! spread {
    ($pair:expr) => {{
        let [a, b] = $pair;
        a * 10 + b
    }};
}

struct Inner {
    a: i64,
    b: i64,
}

struct Outer {
    tag: i64,
    inner: Inner,
}

enum Kind {
    Pair { left: i64, right: i64 },
    Empty,
}

macro_rules! walk {
    ($o:expr, $k:expr) => {{
        let Outer { tag, inner } = $o;
        let Inner { a, b } = inner;
        let rest = match $k {
            Kind::Pair { left, right } => left + right,
            Kind::Empty => 0,
        };
        tag + a * 10 + b * 100 + rest * 1000
    }};
}

macro_rules! first_of {
    ($v:expr) => {{
        let Inner { a, .. } = $v;
        a
    }};
}

macro_rules! typed {
    ($e:expr) => {{
        let name: i64 = $e;
        let x: i64 = 7;
        x * 100 + name
    }};
}

macro_rules! need_some {
    ($o:expr) => {{
        let Some(v) = $o else {
            return 7;
        };
        v * 2
    }};
}

fn doubled(o: Option<i64>) -> i64 {
    need_some!(o)
}

fn main() {
    let a = 100;
    let v = 5;
    let name = 3;
    let x = 1;
    let pair = [3, 4];
    let outer = Outer { tag: 1, inner: Inner { a: 2, b: 3 } };
    let kind = Kind::Pair { left: 4, right: 0 };
    println!("{} {} {} {}", spread!(pair), walk!(outer, kind), doubled(Some(21)), doubled(None));
    println!("{} {}", a, v);
    println!("{} {} {}", typed!(5), name, x);
    println!("{}", first_of!(Inner { a: 8, b: 9 }));
}
