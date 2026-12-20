// kind = "pass"
// stdout = "1\n8\nhi\n7\n3 3\nhi\n2\n5\n"
// exit = 0
//
// A **constructor call's field is an argument**: `tuple_struct` and a tuple
// variant are functions from their fields to the type, so the value written at
// one takes the coercion a written call's argument takes — `Bytes(&v)` where the
// field is declared `&[u8]` is rustc's `&v` → the slice view of `v`, not the
// `&Vec<u8>` itself.
//
// The shape reaches codegen as a wrong value rather than a refusal, which is why
// it is pinned: checking the field against its declared type and stopping at the
// `expect` kept the `&Vec<u8>` in a slot whose readers take two words, so the
// slice's length word was whatever the vector's capacity was. It printed `160`
// for `1` and `49824` before this case's build. A named struct literal
// (`S { s: &v }`) already coerced, and a function argument (`take(&v)`) always
// did; the constructor was the one field position with no coercion behind it.
//
// So every coercion that position takes is here: a vector into a slice of `u8`,
// a vector into a slice of a **non-`u8`** element (the width is the element's,
// not a byte's), a `String` into a `&str`, a `&Box<T>` into a `&T` (rustc's
// deref chain, which was refused as `E0308` before), a **nested** constructor
// whose own field is the slice, a tuple **variant** carrying each of the two
// text shapes, and a `&mut Vec<u16>` into a `&mut [u16]` written through.
// ---
struct Bytes<'a>(&'a [u8]);
struct Wide<'a>(&'a [u16]);
struct WideMut<'a>(&'a mut [u16]);
struct Text<'a>(&'a str);
struct Ref<'a>(&'a i32);
struct Pair<'a>(Bytes<'a>, usize);

enum Message<'a> {
    Text(&'a str),
    Bytes(&'a [u8]),
}

fn main() {
    let v: Vec<u8> = vec![1u8, 2, 3];
    let b = Bytes(&v);
    println!("{}", b.0[0]);

    let wide: Vec<u16> = vec![9u16, 8];
    let w = Wide(&wide);
    println!("{}", w.0[1]);

    let s = String::from("hi");
    let t = Text(&s);
    println!("{}", t.0);

    let n: i32 = 7;
    let boxed: Box<i32> = Box::new(n);
    let r = Ref(&boxed);
    println!("{}", r.0);

    let p = Pair(Bytes(&v), 3);
    println!("{} {}", p.0 .0[2], p.1);

    let m = Message::Text(&s);
    let m2 = Message::Bytes(&v);
    match m {
        Message::Text(text) => println!("{}", text),
        Message::Bytes(bytes) => println!("{}", bytes.len()),
    }
    match m2 {
        Message::Text(text) => println!("{}", text),
        Message::Bytes(bytes) => println!("{}", bytes[1]),
    }

    let mut owned: Vec<u16> = vec![4u16];
    let mw = WideMut(&mut owned);
    mw.0[0] += 1;
    println!("{}", owned[0]);
}
