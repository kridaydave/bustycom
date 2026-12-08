// The bound reached through a struct field. `resolve_adt` resolves a field with a
// scratch diagnostic list and keeps what that list holds only when the field's
// resolution failed, so the refusal has to fail the type and not just name it.
struct S {
    a: [i64; 70000],
}

fn take(_s: S) -> i64 {
    1
}

fn main() {
    println!("{}", 2);
}
