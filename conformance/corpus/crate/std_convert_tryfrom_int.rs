// kind = "pass"
// stdout = "250\nrefused\n0\n1 1\n40000\n"
// exit = 0
//
// `u8::try_from(x)` — rustc's `impl TryFrom<i32> for u8` read at the
// associated-function spelling. The value is a range check at the target width,
// so a value that fits is the `Ok` payload and one that does not is the `Err`;
// the `Err` carries `core::num::TryFromIntError`, which is why the annotation
// below can name it and why the two layout numbers are rustc's (one byte at
// align 1, not a zero-sized type).
//
// The `unwrap_or` line is the one a widening-only checker would pass by
// accident: `-1` narrowed to `u32` does not fit, and the answer is the default
// rather than the wrapping `4294967295`.
//
// The refusal this used to be was the associated item, not the conversion: the
// method spelling `x.try_into()` was already here (`expr/int_try_into.rs`), and
// `u8::try_from(x)` was `E0599`.
// ---
use core::convert::TryFrom;

fn main() {
    let fits: i32 = 250;
    println!("{}", u8::try_from(fits).unwrap());

    let over: i32 = 300;
    match u8::try_from(over) {
        Ok(value) => println!("ok {}", value),
        Err(_error) => println!("refused"),
    }

    let negative: i64 = -1;
    println!("{}", u32::try_from(negative).unwrap_or(0));

    println!(
        "{} {}",
        core::mem::size_of::<core::num::TryFromIntError>(),
        core::mem::align_of::<std::num::TryFromIntError>()
    );

    let typed: Result<u16, std::num::TryFromIntError> = u16::try_from(40000i32);
    println!("{}", typed.unwrap());
}
