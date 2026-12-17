// kind = "pass"
// stdout = "9\n"
// exit = 0
// ---
// A generic function's `*const T` is the element of the argument's own type, so
// an instantiation — here `Slot<E>` — survives the substitution. With no element
// row for the application the return type kept the parameter, and the field read
// through it was an `E0609` on a program rustc runs.
struct Slot<E> {
    tag: usize,
    object: E,
}

struct Handle<T: ?Sized> {
    ptr: *const T,
}

impl<T: ?Sized> Handle<T> {
    fn as_ptr(self) -> *const T {
        self.ptr
    }
}

fn read<E>(h: Handle<Slot<E>>) -> usize {
    let p = h.as_ptr();
    unsafe { (*p).tag }
}

fn main() {
    let s = Slot { tag: 9, object: 3i64 };
    let h = Handle { ptr: &s as *const Slot<i64> };
    println!("{}", read(h));
}
