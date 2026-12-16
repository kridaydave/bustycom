// kind = "pass"
// stdout = "alpha beta gamma\n7 -3 40000000000\n42 z\n1 2\n0 0 4\n107\n"
// exit = 0
// ---
// A `static` whose initialiser is a reference to a constant: `&["alpha", …]` is a
// pointer and a length into read-only data, and the array it points at is itself
// made of `&str` rows that each point at their own bytes. rustc promotes the
// literal out of the temporary it was written in; here the promoted value is what
// the static holds, so nothing is built at run time and nothing can dangle. The
// other reference spellings are here too — a number (`&i32`), a `char`, a struct
// (`&P`), a repeated array (`&[0; 4]`) — and a byte string, which already had a
// place. This is the shape serde_core's `variant_identifier!` writes:
// `static OSSTR_VARIANTS: &[&str] = &["Unix", "Windows"];`.
struct P {
    x: i64,
    y: i64,
}

static NAMES: &[&str] = &["alpha", "beta", "gamma"];
static NUMS: &[i64] = &[7, -3, 40000000000];
static ONE: &i32 = &42;
static LETTER: &char = &'z';
static ORIGIN: &P = &P { x: 1, y: 2 };
static ZEROS: &[i64; 4] = &[0; 4];
static BYTES: &[u8] = b"ok";

fn main() {
    println!("{} {} {}", NAMES[0], NAMES[1], NAMES[2]);
    println!("{} {} {}", NUMS[0], NUMS[1], NUMS[2]);
    println!("{} {}", ONE, LETTER);
    println!("{} {}", ORIGIN.x, ORIGIN.y);
    println!("{} {} {}", ZEROS[0], ZEROS[3], ZEROS.len());
    println!("{}", BYTES[1]);
}
