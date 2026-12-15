// kind = "pass"
// stdout = "42\n42\n21\n12\n"
// exit = 0
//
// A function's address is a value this build can store: `f as *mut ()` and a
// `static` whose initialiser is a function's address are both placed, and the
// call through the transmuted pointer reaches the function that address names.
// The four lines are values the functions compute, never addresses — a link
// that jumped into nothing would not print them, and a leaf answering a
// constant would have to know every one of them.
// ---
fn double(x: u32) -> u32 {
    x * 2
}

fn add_ten(x: u32) -> u32 {
    x + 10
}

static SLOT: fn(u32) -> u32 = double;
static TABLE: [fn(u32) -> u32; 2] = [double, add_ten];

fn main() {
    let p = double as *mut ();
    let g: fn(u32) -> u32 = unsafe { core::mem::transmute(p) };
    println!("{}", g(21));
    println!("{}", SLOT(21));
    println!("{}", TABLE[1](11));
    let n = add_ten as usize;
    let h: fn(u32) -> u32 = unsafe { core::mem::transmute(n) };
    println!("{}", h(2));
}
