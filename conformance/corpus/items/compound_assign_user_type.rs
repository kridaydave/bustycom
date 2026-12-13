// kind = "pass"
// stdout = "9\n203\n8 3\n12\n6\n"
// exit = 0
//
// A compound assignment on a type whose impl the crate wrote is that trait's own
// method — `AddAssign::add_assign(&mut a, b)` — and not the desugared plain
// addition followed by an assignment. `M` implements `AddAssign<u8>` and
// `AddAssign<i64>` and no plain `Add` at all, so a build that desugars has nothing
// to call, and one that calls the plain operator would take the wrong parameter:
// the `i64` step alone moves the value by two hundred, which is why the second line
// is 203 rather than 5. The operand picks the impl, as it does for `+` itself.
//
// The first line is the built-in shape, which is the desugar and must stay one: an
// `i64` has no impl row to find. The third is a place reached through a field, the
// fourth an index, the fifth a loop body — all three are a place, which is what a
// mutable receiver needs and what a value receiver could not give.
// ---
use core::ops::AddAssign;

struct M {
    v: i64,
}

impl AddAssign<u8> for M {
    fn add_assign(&mut self, r: u8) {
        self.v += r as i64;
    }
}

impl AddAssign<i64> for M {
    fn add_assign(&mut self, r: i64) {
        self.v += r * 100;
    }
}

struct N {
    inner: M,
    w: u8,
}

fn main() {
    let mut x: i64 = 1;
    x += 2;
    x *= 3;
    x |= 8;
    println!("{}", x);
    let mut m = M { v: 1 };
    m += 2u8;
    m += 2i64;
    println!("{}", m.v);
    let mut n = N { inner: M { v: 5 }, w: 1 };
    n.inner += 3u8;
    n.w += 2;
    println!("{} {}", n.inner.v, n.w);
    let mut arr = [1i64, 2, 3];
    arr[1] += 10;
    println!("{}", arr[1]);
    let mut s = 0u8;
    for _ in 0..3 {
        s += 2;
    }
    println!("{}", s);
}
