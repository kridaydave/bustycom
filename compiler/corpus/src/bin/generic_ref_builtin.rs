// `&U` instantiated at a builtin by an explicit turbofish. A `String` and a
// `Vec<u8>` behind a reference are the `RefTo` rows a written `&String` and
// `&Vec<u8>` already resolve to, so the parameter takes that reference instead of
// failing the instantiation — which is what made this shape report a definition
// that "is not a function or a type this build instantiates" about a call rustc
// accepts.
fn id<U>(_t: &U) -> u64 {
    1
}

struct Point {
    x: i64,
}

fn main() {
    let s: String = String::from("x");
    let v: Vec<u8> = vec![1, 2, 3];
    let p = Point { x: 7 };
    println!("{} {} {}", id::<String>(&s), id::<Vec<u8>>(&v), id::<Point>(&p));
}
