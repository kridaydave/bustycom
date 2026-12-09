// kind = "pass"
// stdout = "1 2\n7 1000\n1000\n"
// exit = 0
//
// A type's type arguments are its call's: `MaybeUninit::<u8>::uninit()` is
// `<MaybeUninit<u8>>::uninit`, and the instantiation is the one the value has —
// `size_of_val` reads one byte and two for the two payloads. The same spelling on a
// crate's own generic names its parameter too.
// ---
use core::mem::{size_of_val, MaybeUninit};

struct Boxed<T> {
    value: T,
}

impl<T> Boxed<T> {
    fn of(value: T) -> Boxed<T> {
        Boxed { value }
    }
}

fn main() {
    let mut small = MaybeUninit::<u8>::uninit();
    let mut wide = MaybeUninit::<u16>::uninit();
    unsafe {
        small.write(7);
        wide.write(1000);
    }
    println!("{} {}", size_of_val(&small), size_of_val(&wide));
    unsafe {
        println!("{} {}", small.assume_init(), wide.assume_init());
    }

    let b = Boxed::<u16>::of(1000);
    println!("{}", b.value);
}
