// kind = "pass"
// stdout = "(4, 4)\n(5, 5)\n(7, 7, 7)\n(9, 9)\n1 2\n"
// exit = 0
//
// A `Copy` bound on a *method's own* type parameter, in the body that reads the value
// twice. rustc accepts all four shapes; this build accepted only the free function's,
// because a marker bound is recorded by name only while the trait it names has no row
// yet. `Copy` resolves to its materialised row inside an `impl` and to a bare name in a
// free function, so the same written bound registered two ways and the body's
// copyability bookkeeping read the difference as "not `Copy`" — `E0382`, use of moved
// value, on a program rustc compiles.
//
// The free function is here on purpose: it is the arm that already worked, so a build
// that refuses the row fails on the method shapes and a build that passes it cannot be
// passing because the bound was ignored everywhere. The inline bound and the `where`
// clause are both written because they take different paths to the parameter row, and
// the associated function has no receiver because the receiver is not what decided it.
// The last line is a `#[derive(Copy, Clone)]` struct read twice through a method,
// which is the shape the call sites judge: the marker is enforced as well as recorded.
// ---
fn pair<T: Copy>(k: T) -> (T, T) {
    (k, k)
}

#[derive(Copy, Clone)]
struct Cell {
    a: u8,
    b: u8,
}

struct Meter {
    v: u64,
}

impl Meter {
    fn twice<K: Copy>(&self, k: K) -> (K, K) {
        (k, k)
    }
    fn thrice<K>(&self, k: K) -> (K, K, K)
    where
        K: Copy,
    {
        (k, k, k)
    }
    fn assoc<K: Copy>(k: K) -> (K, K) {
        (k, k)
    }
    fn cells(&self, c: Cell) -> Cell {
        c
    }
}

fn main() {
    let m = Meter { v: 1 };
    let a: (u64, u64) = pair(4u64);
    let b: (u64, u64) = m.twice(5u64);
    let t: (u64, u64, u64) = m.thrice(7u64);
    let s: (u64, u64) = Meter::assoc(9u64);
    println!("{:?}", a);
    println!("{:?}", b);
    println!("{:?}", t);
    println!("{:?}", s);
    let c = Cell { a: 1, b: 2 };
    let d = m.cells(c);
    println!("{} {}", c.a, d.b);
}
