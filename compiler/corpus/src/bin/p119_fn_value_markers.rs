//! The marker bounds a function value takes: a function item, a function pointer
//! and a closure are each one code address — a closure beside the environment it
//! captured — so `Copy`, `Clone`, `Send`, `Sync` and `Sized` hold for all three,
//! and a closure's answer is its captures' own (rustc's rule, so a `&mut` capture
//! takes neither `Copy` nor `Clone`).
//!
//! It is the shape clap_builder writes: `TypedValueParser::map` declares
//! `F: Fn(Self::Value) -> T + Clone` and `MapValueParser<P, F>` derives `Clone`,
//! so `StringValueParser::new().map(..)` asks `Clone` of whatever `F` became —
//! the item, or the pointer the declared `type Parser` coerces it to. Every row
//! asserts the value it hands back, not that the bound was satisfied.

fn add(x: i64) -> i64 {
    x + 1
}

fn copied<F: Copy>(f: F) -> F {
    f
}

fn cloned<F: Clone>(f: F) -> F {
    f.clone()
}

fn call_it(f: fn(i64) -> i64, x: i64) -> i64 {
    f(x)
}

struct Held {
    f: fn(i64) -> i64,
}

fn main() {
    // The function item itself: not coerced anywhere here, because no position
    // declares a pointer for it, and still `Clone` and `Copy`.
    let item = add;
    let one = cloned(item);
    println!("{}", one(1));
    let two = copied(item);
    println!("{}", two(2));

    // The pointer the item coerces to where the type is declared.
    let pointer: fn(i64) -> i64 = add;
    let three = cloned(pointer);
    println!("{}", three(3));
    let four = copied(pointer);
    println!("{}", four(4));

    // A closure that captured nothing, and one that captured a `Copy` local.
    let none = || 7;
    let five = cloned(none);
    println!("{}", five());

    let n = 10;
    let step = move || n + 1;
    let six = cloned(step);
    println!("{}", six());

    // A pointer read out of a field is the declared type's value.
    let held = Held { f: add };
    println!("{}", call_it(held.f, 5));
}
