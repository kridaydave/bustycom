// kind = "pass"
// stdout = "41 41\n"
// exit = 0
//
// An `unsafe fn` hands back a borrow it took through a raw pointer that arrived
// by value: `unsafe fn view(p: NonNull<Table>) -> &'static Table { &*p.as_ptr() }`.
// That is `anyhow`'s `vtable(p: NonNull<ErrorImpl>) -> &'static ErrorVTable`, and
// its `Ref::deref(self) -> &'a T` — the wrapper taken by value, its `NonNull`
// field read out, the pointee handed back. The unsafe contract is what makes the
// borrow sound, and it is the same contract rustc reads the return lifetime from.
//
// The second line goes through the receiver-by-value form, so a compiler that
// only accepted the named-parameter spelling would print one number.
// ---
use core::marker::PhantomData;
use core::ptr::NonNull;

struct Table {
    n: u64,
}

struct Ref<'a, T> {
    ptr: NonNull<T>,
    marker: PhantomData<&'a T>,
}

impl<'a, T> Ref<'a, T> {
    fn of(value: &'a T) -> Self {
        Ref { ptr: NonNull::from(value), marker: PhantomData }
    }

    unsafe fn deref(self) -> &'a T {
        unsafe { &*self.ptr.as_ptr() }
    }
}

unsafe fn view(p: NonNull<Table>) -> &'static Table {
    unsafe { &*p.as_ptr() }
}

fn main() {
    let table = Table { n: 41 };
    let p = NonNull::from(&table);
    let wrapper: Ref<'_, Table> = Ref::of(&table);
    println!("{} {}", unsafe { view(p) }.n, unsafe { wrapper.deref() }.n);
}
