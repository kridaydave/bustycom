// kind = "pass"
// stdout = "2 9\n12 18\n104\n2\n"
// exit = 0
//
// A turbofish in a **value** position names one instantiation's address. A
// generic function's own name has none — one address would have to stand for
// every `T` — so `width::<u8>` is the item instantiated at `u8`, and it goes
// wherever a `fn(i64) -> i64` is wanted: a binding, a struct field, an argument.
// anyhow writes every entry of its `ErrorVTable` this way
// (`object_drop::<BoxedError>`, `src/error.rs:255`), where the type parameter
// appears nowhere in the signature and only the turbofish says which one.
//
// `width` is that shape: `T` is in neither the parameters nor the return, so
// the answer `size_of::<T>()` is the only evidence of *which* instance was
// emitted — 2, 12 and 104 would read the same for a build that emitted one body
// per name rather than one per instantiation.
// ---
use std::mem::size_of;

fn width<T>(addend: i64) -> i64 {
    size_of::<T>() as i64 + addend
}

struct Table {
    narrow: fn(i64) -> i64,
    wide: fn(i64) -> i64,
}

fn through(f: fn(i64) -> i64, value: i64) -> i64 {
    f(value)
}

fn len_of<T>(text: &str) -> usize {
    size_of::<T>() - size_of::<T>() + text.len()
}

fn main() {
    let one: fn(i64) -> i64 = width::<u8>;
    let nine: fn(i64) -> i64 = width::<u64>;
    println!("{} {}", one(1), nine(1));
    let table = Table { narrow: width::<u16>, wide: width::<u64> };
    println!("{} {}", (table.narrow)(10), (table.wide)(10));
    println!("{}", through(width::<u32>, 100));
    let text: fn(&str) -> usize = len_of::<&str>;
    println!("{}", text("id"));
}
