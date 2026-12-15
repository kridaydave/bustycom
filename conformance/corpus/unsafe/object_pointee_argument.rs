// kind = "pass"
// stdout = "16 8 7\n"
// exit = 0
//
// The dyn-erasure idiom: a `#[repr(transparent)]` wrapper over `NonNull<T>` whose
// parameter relaxes to `?Sized`, instantiated at a trait object. `anyhow`'s
// `Ref<'a, T>` and `Own<T>` are this shape, and the two words are what makes its
// error type nameable at all — the object type has no size, so a pointer to one
// is the fat pair and a thin word would read a vtable slot as a length.
//
// The sizes are the contract: a wrapper over the object is two words where one
// over an `i64` is one — the `?Sized` argument is what makes the difference — and
// the read through the object's own pointer is the value behind it.
// ---
use core::marker::PhantomData;
use core::mem::size_of;
use core::ptr::NonNull;

#[repr(transparent)]
struct Obj<'a, T: ?Sized> {
    ptr: NonNull<T>,
    marker: PhantomData<&'a T>,
}

impl<'a, T: ?Sized> Obj<'a, T> {
    fn of(value: &'a T) -> Self {
        Obj { ptr: NonNull::from(value), marker: PhantomData }
    }
}

trait Greet {
    fn greet(&self) -> i64;
}

struct Seven {
    n: i64,
}

impl Greet for Seven {
    fn greet(&self) -> i64 {
        self.n
    }
}

fn read(object: &dyn Greet) -> i64 {
    object.greet()
}

fn main() {
    let value = 7i64;
    let plain: Obj<'_, i64> = Obj::of(&value);
    let named: Obj<'_, Seven> = Obj::of(&Seven { n: 7 });
    let held = plain.ptr.as_ptr() as usize != named.ptr.as_ptr() as usize;
    println!("{} {} {}", size_of::<Obj<'static, dyn Greet>>(), size_of::<Obj<'static, i64>>(), if held { read(&Seven { n: 7 }) } else { 0 });
}
