// kind = "pass"
// stdout = "P { name: \"x\", n: 1 }\n"
// exit = 0
//
// `{:?}` of a `&P`: a user type formats through its own `Debug`, which takes the
// value by reference and releases nothing, so a reference to it is printed as it
// always was. Only the two builtin heap values are refused behind a reference.
// ---
#[derive(Debug)]
struct P {
    name: String,
    n: i64,
}

fn main() {
    let p = P { name: String::from("x"), n: 1 };
    let r = &p;
    println!("{:?}", r);
}
