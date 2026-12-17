// kind = "pass"
// stdout = "true false true false false\n"
// exit = 0
// notes = "`core::mem::needs_drop` answers rustc's question for a `String`, a struct of scalars, a struct holding one, `ManuallyDrop<String>` and a scalar."
// ---
//
// rustc answers `needs_drop::<T>()` from the type's drop glue, and so does this
// build: the constant comes from the same predicate the emitter uses to decide
// whether a release exists at all, so the two cannot disagree. The five prints are
// a buffer owner, a struct of scalars, a struct whose field owns a buffer, the
// wrapper whose whole purpose is to answer `false`, and a scalar.
use core::mem::needs_drop;
use core::mem::ManuallyDrop;

struct Plain(u8, u32);

struct Owns(String);

fn main() {
    println!(
        "{} {} {} {} {}",
        needs_drop::<String>(),
        needs_drop::<Plain>(),
        needs_drop::<Owns>(),
        needs_drop::<ManuallyDrop<String>>(),
        needs_drop::<u8>()
    );
}
