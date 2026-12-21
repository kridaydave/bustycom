// A `move` closure over a `Copy` local *copies* the value: the binding keeps it
// and rustc lets the program read it again after the closure is built. The
// capture was lowered as a take whatever the type, so it zeroed the place it
// copied from — `let q = 3u64; let _f = move || q; println!("{}", q);` printed
// `0` where rustc prints `3`, exiting 0 and printing a plausible number that
// nothing in the tree compared.
//
// The contrast is the diagnosis: a non-`Copy` capture really is taken (its
// refusal is `closure_move_of_a_string_then_read.rs`, which must keep answering
// E0382), and a closure that *borrows* the local is right either way. So the
// take is the `Copy` question, and every row here reads the outer local after
// the closure was built.
//
// One row per shape the take could have zeroed: the widths, a `bool`, a `char`,
// a two-field `Copy` struct read whole and by field, an array, a reference, a
// read before the capture beside one after, two closures over one local, and a
// closure whose body uses the capture it copied.
#[derive(Clone, Copy)]
struct Pair {
    a: u64,
    b: u8,
}

fn main() {
    let q8: u8 = 3;
    let _f = move || q8;
    println!("u8 {}", q8);

    let q: u64 = 18446744073709551615;
    let _g = move || q;
    println!("u64 {}", q);

    let b = true;
    let c = 'x';
    let _h = move || b;
    let _i = move || c;
    println!("bool {} char {}", b, c);

    let p = Pair { a: 7, b: 9 };
    let _j = move || p.a;
    println!("struct fields {} {}", p.a, p.b);

    let whole = Pair { a: 11, b: 2 };
    let sum = move || whole.a + whole.b as u64;
    println!("struct whole {} {}", whole.a, sum());

    let arr = [1u64, 2, 3];
    let _k = move || arr[0];
    println!("array {} {} {}", arr[0], arr[1], arr[2]);

    let v = 41u64;
    let r = &v;
    let _l = move || *r;
    println!("reference {}", *r + 1);

    let before = 5u64;
    println!("before {}", before);
    let _m = move || before;
    println!("before again {}", before);

    let t = 5u64;
    let f1 = move || t + 1;
    let f2 = move || t + 2;
    println!("twice {} {} {}", t, f1(), f2());

    let u = 6u64;
    let f3 = move || u * 7;
    println!("uses {} {}", u, f3());

    let w = 9u64;
    let f4 = move || w;
    let n = f4();
    println!("after call {} {}", n, w * 2);

    let nested = 8u64;
    let outer = move || {
        let inner = move || nested + 1;
        inner() + nested
    };
    println!("nested {} {}", nested, outer());
}
