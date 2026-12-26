// kind = "pass"
// stdout = "6\n"
// exit = 0
// ---
//
// A method whose parameter is bounded `F: Fn(Self::Value) -> T` and whose return
// names `F` only: passing a named function item must coerce it to the expected
// `fn` pointer and project T from its return type. clap_builder's
// `TypedValueParser::map(String::into_boxed_str)` is this shape, and its
// `MapValueParser<Self, fn(..)>` return type is the expected type that pins F.
struct Map<P, F> {
    p: P,
    f: F,
}

trait P {
    type V;

    fn map<T, F: Fn(Self::V) -> T + Clone>(self, f: F) -> Map<Self, F>
    where
        Self: Sized,
        T: Clone,
    {
        Map { p: self, f: f }
    }
}

struct S;

impl P for S {
    type V = i32;
}

fn twice(x: i32) -> i64 {
    (x * 2) as i64
}

fn main() {
    let m: Map<S, fn(i32) -> i64> = S.map(twice);
    println!("{}", (m.f)(3));
}
