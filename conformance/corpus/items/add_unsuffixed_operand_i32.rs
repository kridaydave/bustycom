// kind = "pass"
// stdout = "12\n3\n102\n"
// exit = 0
//
// The same type and the same fallback, one impl further: `M` also implements
// `Add<i32>`, so the unsuffixed `2` settles at `i32` and answers *that* impl —
// 12, not the `u8` impl's 3 and not the `i64` impl's 102. The suffixed operands
// are the other half of the rule: where the program says which impl it means, the
// operand's own type decides and the fallback never runs.
//
// A fix that refused every unsuffixed operand would pass the `errors` row beside
// this one and fail here.
// ---
use core::ops::Add;

struct M {
    v: i64,
}

impl Add<u8> for M {
    type Output = i64;
    fn add(self, r: u8) -> i64 {
        self.v + r as i64
    }
}

impl Add<i64> for M {
    type Output = i64;
    fn add(self, r: i64) -> i64 {
        self.v * 100 + r
    }
}

impl Add<i32> for M {
    type Output = i64;
    fn add(self, r: i32) -> i64 {
        self.v * 10 + r as i64
    }
}

fn main() {
    println!("{}", M { v: 1 } + 2);
    println!("{}", M { v: 1 } + 2u8);
    println!("{}", M { v: 1 } + 2i64);
}
