// itoa's `Buffer::new` writes the payload type on the type rather than on the
// function — `MaybeUninit::<u8>::uninit()` — and the two lists are one list: the
// call is `<MaybeUninit<u8>>::uninit`, so the written arguments instantiate the
// type the function is reached through. The sizes below read that instantiation
// back: a `MaybeUninit<u8>` is one byte and a `MaybeUninit<u16>` two, so a list
// read as the function's would size both the same. itoa's own line wraps the call
// in an array, which this build's array element rule reaches separately.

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
