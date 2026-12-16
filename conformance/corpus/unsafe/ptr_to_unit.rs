// kind = "pass"
// stdout = "8 8 16 16 16 16\n123456789abcdef0 true true true true\ntrue false\n"
// exit = 0
// ---
// A raw pointer to a zero-sized pointee is one word: `*mut ()` is C's `void*`,
// and nothing about its width asks `()` for a layout. A raw pointer to a slice
// is the slice's own pair of words instead, so `*mut [u8]` is twice as wide —
// absent and zero-sized are different questions, and `*mut ()` is a type of its
// own rather than a second name for the unit value. The one-word pointer carries
// an address the way any other does: through a cast and back, beside a null it is
// not equal to, and inside an `Option` whose tag is a second word.
struct Slot {
    tag: u32,
    slot: *mut (),
}

fn main() {
    println!(
        "{} {} {} {} {} {}",
        core::mem::size_of::<*mut ()>(),
        core::mem::size_of::<*const ()>(),
        core::mem::size_of::<*mut [u8]>(),
        core::mem::size_of::<*const [u8]>(),
        core::mem::size_of::<Slot>(),
        core::mem::size_of::<Option<*mut ()>>()
    );
    let mut value: u64 = 0x1234_5678_9abc_def0;
    let erased: *mut () = &mut value as *mut u64 as *mut ();
    let null: *mut () = 0 as *mut ();
    let real: Option<*mut ()> = Some(erased);
    let nothing: Option<*mut ()> = None;
    let read = unsafe { *(erased as *mut u64) };
    let real_is_live = match real {
        Some(back) => !back.is_null() && back == erased,
        None => false,
    };
    let nothing_is_none = match nothing {
        None => true,
        Some(_) => false,
    };
    println!(
        "{:x} {} {} {} {}",
        read,
        !erased.is_null(),
        null.is_null(),
        real_is_live,
        nothing_is_none
    );
    println!(
        "{} {}",
        core::any::TypeId::of::<*mut ()>() == core::any::TypeId::of::<*mut ()>(),
        core::any::TypeId::of::<*mut ()>() == core::any::TypeId::of::<()>()
    );
}
