// kind = "pass"
// stdout = "9\n5\n3\n11\n7\n"
// exit = 0
//
// `<S as Tr<u8>>::Out`: a trait-qualified associated type written with the
// application it is projected through. Both front ends handed the type position
// the opaque text of the whole path and refused it, so no program of this shape
// compiled at all.
//
// Two impls of the trait for one type is the case that has to hold: `Tr<u8>` and
// `Tr<i64>` bind different types, so a projection settled by "the one impl" finds
// neither, and every place the type is written — a parameter, a call, a struct
// field, a return type either bare or inside `Result` — has to name the binding
// the written arguments select. The field is read through the value it holds, so a
// layout taken from the unsettled projection would store four bytes into one.
// ---
trait Tr<A> {
    type Out;
}

struct S;

impl Tr<u8> for S {
    type Out = u8;
}

impl Tr<i64> for S {
    type Out = i64;
}

fn param(v: <S as Tr<u8>>::Out) -> u16 {
    v as u16
}

fn need(v: <S as Tr<u8>>::Out) -> u16 {
    v as u16
}

struct Holder {
    field: <S as Tr<u8>>::Out,
}

fn answer() -> Result<u16, <S as Tr<u8>>::Out> {
    Ok(11u16)
}

fn answer64() -> <S as Tr<i64>>::Out {
    7i64
}

fn main() {
    println!("{}", param(9u8));
    let h = Holder { field: 5u8 };
    println!("{}", h.field as u16);
    println!("{}", need(3u8));
    let a = answer();
    println!("{}", match a { Ok(v) => v, Err(e) => e as u16 });
    println!("{}", answer64());
}
