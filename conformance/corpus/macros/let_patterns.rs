// kind = "pass"
// stdout = "34 42 42 7\n100 5\n"
// exit = 0
//
// A destructuring `let` written in a `macro_rules!` transcriber: an array
// pattern, a named-field struct pattern, and a `let`-`else` over an `Option`,
// whose `else` block diverges out of the enclosing function. Every binding is a
// def-site name, so the macro's `a`, `x` and `v` neither shadow nor capture the
// caller's, which keep their own values.
// ---
macro_rules! spread {
    ($pair:expr) => {{
        let [a, b] = $pair;
        a * 10 + b
    }};
}
struct Point { x: i64, y: i64 }
macro_rules! sum_point {
    ($p:expr) => {{
        let Point { x, y } = $p;
        x + y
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
    let pair = [3, 4];
    let point = Point { x: 20, y: 22 };
    println!("{} {} {} {}", spread!(pair), sum_point!(point), doubled(Some(21)), doubled(None));
    println!("{} {}", a, v);
}
