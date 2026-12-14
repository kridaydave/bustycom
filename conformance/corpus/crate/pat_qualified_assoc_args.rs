// kind = "pass"
// stdout = "3\n5\n9\n11\n"
// exit = 0
//
// `<T as Trait<Args>>::Assoc` — a qualified path whose trait carries a type
// argument — in every type position a crate writes it: a return type, a `let`
// annotation, a struct field, a parameter, and inside another applied type. Both
// front ends previously handed the type position the opaque string
// `< S as Tr < u8 > > :: Out` and refused the whole shape.
//
// The two impls are what make the arguments load-bearing: `S: Tr<u8>` binds
// `Out` to `u16` and `S: Tr<i64>` binds `Out` to `i32`, so a build that keyed the
// projection by the trait alone reads one where the program wrote the other. The
// field is the case that used to reach the backend as four bytes stored into a
// two-byte slot: its layout was taken from the unresolved row while its use read
// the binding.
//
// The last line is the same projection inside `Result<u16, …>`. An instantiation
// of a shipped type is a def of its own, keyed by the arguments it was made with,
// so `Result<u16, <…>::Out>` and `Result<u16, u16>` are two types until the
// projection inside the first is settled.
// ---
trait Tr<U> {
    type Out;
    fn make(u: U) -> Self::Out;
}

struct S;

impl Tr<u8> for S {
    type Out = u16;
    fn make(u: u8) -> u16 {
        u as u16
    }
}

impl Tr<i64> for S {
    type Out = i32;
    fn make(v: i64) -> i32 {
        v as i32
    }
}

struct Holder {
    field: <S as Tr<u8>>::Out,
}

fn ret() -> <S as Tr<u8>>::Out {
    S::make(3u8)
}

fn param(v: <S as Tr<i64>>::Out) -> i32 {
    v
}

fn answer() -> Result<u16, <S as Tr<u8>>::Out> {
    Ok(11u16)
}

fn main() {
    let annotated: <S as Tr<u8>>::Out = ret();
    println!("{}", annotated);

    let holder = Holder { field: 5u16 };
    println!("{}", holder.field);

    println!("{}", param(9i32));

    let answered: Result<u16, <S as Tr<u8>>::Out> = answer();
    println!("{}", match answered {
        Ok(value) => value,
        Err(_unreachable) => 0,
    });
}
