// kind = "pass"
// stdout = "true false\nfalse\nfalse\nfalse\nfalse\ntrue\ntrue true\ntrue false\n"
// exit = 0
//
// `core::any::TypeId`: one type's identity as a value a crate compares. Every row
// is a question rustc and this build answer the same way, and each row can fail
// on its own:
//
//   * a type is itself, and `u8` is not `i8` — the identity is not one constant;
//   * two distinct structs differ, and two *identical* declared structs differ
//     too: the same fields are not the same type, because identity is the
//     declaration and not the layout;
//   * a unit struct is not `()` even though both are zero sized;
//   * an alias names its underlying type (`type Byte` for `u8`), while a
//     container's argument is part of its identity (`Vec<u8>` is not `Vec<i8>`);
//   * a generic instantiation is its arguments: `TypeId::of::<T>()` on the same
//     `T` twice agrees, which is the whole reason a caller can pass one in.
//
// The value uses rustc's own shape — `TypeId::of::<T>()` and equality — so the same
// program compiles under both compilers. The bytes of the number differ (this
// build folds its own 64-bit hash of the type's mangled identity), so nothing here
// prints an id: a number would be a test of this build's hash against rustc's,
// not of the property anyhow needs.
// ---
use core::any::TypeId;

struct A;
struct Empty;
struct SameFields {
    value: u8,
}
struct OtherFields {
    value: u8,
}
type Byte = u8;

fn itself<T: 'static>() -> bool {
    TypeId::of::<T>() == TypeId::of::<T>()
}

fn differs<X: 'static, Y: 'static>() -> bool {
    TypeId::of::<X>() != TypeId::of::<Y>()
}

fn main() {
    println!("{} {}", TypeId::of::<u8>() == TypeId::of::<u8>(), TypeId::of::<u8>() == TypeId::of::<i8>());
    println!("{}", TypeId::of::<A>() == TypeId::of::<Empty>());
    println!("{}", TypeId::of::<SameFields>() == TypeId::of::<OtherFields>());
    println!("{}", TypeId::of::<A>() == TypeId::of::<()>());
    println!("{}", TypeId::of::<Vec<u8>>() == TypeId::of::<Vec<i8>>());
    println!("{}", TypeId::of::<u8>() == TypeId::of::<Byte>());
    println!("{} {}", itself::<A>(), itself::<Vec<u8>>());
    println!("{} {}", differs::<A, u8>(), differs::<A, A>());
}
