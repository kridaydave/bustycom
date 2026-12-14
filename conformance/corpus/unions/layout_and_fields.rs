// kind = "pass"
// stdout = "8 4\n3 7\n1.5\n10\n"
// exit = 0
//
// A union is `max(field size)` rounded up to `max(field align)`, and every field
// starts at offset 0. `U`'s largest field is 6 bytes at alignment 2, its widest
// alignment is 4, so the type is 8 bytes at alignment 4: a build that read the
// first field's width (1, align 1) or laid the fields end to end like a struct (12)
// answers a different number.
//
// The write over the array and the read back is the half a struct cannot emulate:
// writing `b` puts new bytes at offset 0, so a build that gave each field a slot of
// its own would read the array's bytes back and print nonsense instead of `1.5`.
// ---
use core::mem::{align_of, size_of};

union U {
    small: u8,
    a: [u16; 3],
    b: f32,
}

fn main() {
    println!("{} {}", size_of::<U>(), align_of::<U>());
    let mut u = U { a: [3, 7, 1] };
    let arr = unsafe { u.a };
    println!("{} {}", arr[0], arr[1]);
    u.b = 1.5;
    println!("{}", unsafe { u.b });
    let w = U { small: 10 };
    let v = w;
    println!("{}", unsafe { v.small });
}
