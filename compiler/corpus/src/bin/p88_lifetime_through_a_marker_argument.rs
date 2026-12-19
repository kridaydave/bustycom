// A lifetime carried through a **marker type's argument**: `Ref<'a, T>` stores it as
// `PhantomData<&'a T>` and keeps the address as a raw pointer, so neither the
// parameter's syntax nor its fields show a `&` — and rustc still elides the returned
// `&u32` from `'a`, because the declaration wrote a lifetime. That is the shape
// `anyhow`'s `ptr::Ref` has (`fn error(this: Ref<Self>) -> &(dyn StdError + ...)`),
// and a build whose rule counts only a written `&` refuses the signature. The body is
// the caller's own address, so the printed value is the caller's.
use core::marker::PhantomData;

struct Ref<'a, T> {
    p: *const T,
    lifetime: PhantomData<&'a T>,
}

fn make<'a>(p: &'a u32) -> Ref<'a, u32> {
    Ref { p, lifetime: PhantomData }
}

unsafe fn view<'a>(r: Ref<'a, u32>) -> &'a u32 {
    unsafe { &*r.p }
}

fn main() {
    let x = 41u32;
    let r = make(&x);
    unsafe { println!("{}", *view(r)) };
}
