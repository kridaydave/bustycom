// kind = "pass"
// stdout = "7 false 0 true\n2 9\n18446744073709551615\n5 8\n7\n"
// exit = 0
// ---
// A `static` whose value is a raw pointer cast from a number: the address is a
// bit pattern this evaluation folds to an integer and the object holds as one
// word, so no symbol and no relocation is involved. `*mut ()` is the shape a
// dispatch slot is written as, and it sits in a struct beside a field the way
// memchr's does. A pointer whose value is a *function's* address is the other
// kind — a symbol the linker relocates — and must keep printing its own value.
struct Slot {
    tag: usize,
    slot: *mut (),
}

fn answer() -> u8 {
    7
}

fn main() {
    static mut LIVE: *const u8 = 7 as *const u8;
    static mut NULL: *mut u8 = 0 as *mut u8;
    static mut SLOT: Slot = Slot { tag: 2, slot: 9 as *mut () };
    static mut NEGATIVE: *const u8 = (-1i64) as *const u8;
    static mut WRITTEN: *mut u8 = 5 as *mut u8;
    static ADDRESS: fn() -> u8 = answer;
    unsafe {
        println!("{} {} {} {}", LIVE as usize, LIVE.is_null(), NULL as usize, NULL.is_null());
        let tag = SLOT.tag;
        println!("{} {}", tag, SLOT.slot as usize);
        println!("{}", NEGATIVE as usize);
        print!("{} ", WRITTEN as usize);
        WRITTEN = 8 as *mut u8;
        println!("{}", WRITTEN as usize);
    }
    println!("{}", ADDRESS());
}
