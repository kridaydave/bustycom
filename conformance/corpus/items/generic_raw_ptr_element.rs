// kind = "pass"
// stdout = "5\n9\ntrue\n"
// exit = 0
//
// A type parameter as a raw pointer's pointee. The element rule at registration
// refused `*const T` outright — "a raw pointer to `{type parameter}` … is not
// implemented in this build" — so the shape was unwritable and the walk's
// `Ty::RawPtr` arm could never be reached from a source program. A parameter is the
// one element an instantiation supplies: the pointer is one word whatever `T` turns
// out to be, and every read through it is checked where the call names the type.
// The declaration is accepted now and the element substitutes, so `read::<i64>` and
// `write::<u8>` are rustc's program.
// ---
fn read<T: Copy>(p: *const T) -> T { unsafe { *p } }
fn write<T: Copy>(p: *mut T, v: T) { unsafe { *p = v } }

fn main() {
    let n = 5i64;
    println!("{}", read(&n as *const i64));
    let mut m = 1u8;
    write(&mut m as *mut u8, 9u8);
    println!("{}", read(&m as *const u8));
    let b = true;
    println!("{}", read(&b as *const bool));
}
