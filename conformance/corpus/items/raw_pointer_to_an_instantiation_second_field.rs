// kind = "pass"
// stdout = "3\n"
// exit = 0
// ---
// A raw pointer is the only sight this body has of `Slot<i64>`, and the field it
// reads is the second one. A `getelementptr` whose base type the module names but
// never declares is an opaque struct to LLVM (`base element of getelementptr must
// be sized`) and, to the native encoder, a type of no bytes at all — which answers
// offset zero for every field, so a read of the first field cannot tell the two
// apart.
struct Slot<E> {
    tag: usize,
    object: E,
}

fn second<E: Copy>(p: *const Slot<E>) -> E {
    unsafe { (*p).object }
}

fn main() {
    let s = Slot { tag: 9, object: 3i64 };
    println!("{}", second::<i64>(&s as *const Slot<i64>));
}
