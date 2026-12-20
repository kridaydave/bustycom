// A constructor call's field coerces to the field's declared type — a `&Vec<T>`
// written at a `&[T]` field is the slice view of the vector, as it already is at
// a `let` annotation, a function argument and a named struct literal.
//
// The shape is the one wrong-value class people write: `It(&v)` kept the
// `&Vec<u8>` in a two-word slot, so reading `it.0[0]` indexed the vector's own
// words and printed `160` for `1` and `49824` for `5`. The constructors below are
// every spelling the position takes — a vector into a slice of `u8` and of a
// wider element, a `String` into a `&str`, a `&Box<T>` into a `&T` (rustc's deref
// chain), a nested constructor, a tuple variant, a `&mut` view written through,
// and a generic constructor whose parameter the argument settles.
//
// The control is the same three values through a `let`, a function parameter and
// a named field, which all coerced before this program existed.

struct Bytes<'a>(&'a [u8]);
struct Wide<'a>(&'a [u16]);
struct WideMut<'a>(&'a mut [u16]);
struct Text<'a>(&'a str);
struct Ref<'a>(&'a i32);
struct Pair<'a>(Bytes<'a>, usize);
struct Wrapped<T>(T);
struct Named<'a> {
    bytes: &'a [u8],
}

enum Message<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

fn takes(slice: &[u8]) -> u8 {
    slice[1]
}

fn main() {
    let v: Vec<u8> = vec![1u8, 2, 3];
    let bytes = Bytes(&v);
    println!("{} {}", bytes.0[0], bytes.0.len());

    let wide: Vec<u16> = vec![9u16, 8];
    let w = Wide(&wide);
    println!("{} {}", w.0[0], w.0[1]);

    let s = String::from("hi");
    let t = Text(&s);
    println!("{}", t.0);

    let n: i32 = 7;
    let boxed: Box<i32> = Box::new(n);
    let r = Ref(&boxed);
    println!("{}", r.0);

    let p = Pair(Bytes(&v), v.len());
    println!("{} {}", p.0 .0[2], p.1);

    let wrapped = Wrapped(&v);
    println!("{}", wrapped.0[0]);

    let named = Named { bytes: &v };
    println!("{}", named.bytes[1]);

    let text = Message::Text(&s);
    let some_bytes = Message::Bytes(&v);
    match text {
        Message::Text(written) => println!("{}", written),
        Message::Bytes(read) => println!("{}", read.len()),
    }
    match some_bytes {
        Message::Text(written) => println!("{}", written),
        Message::Bytes(read) => println!("{}", read[1]),
    }

    let mut owned: Vec<u16> = vec![4u16];
    {
        let mw = WideMut(&mut owned);
        mw.0[0] += 2;
    }
    println!("{}", owned[0]);

    let annotated: &[u8] = &v;
    println!("{} {} {}", annotated[0], takes(&v), bytes.0[1]);
}
