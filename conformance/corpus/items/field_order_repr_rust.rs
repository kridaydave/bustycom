// kind = "pass"
// stdout = "padded 16 8\nwide 32 16\nnested 24 8\ntuple 16 8\ncee 24 8\nruns 12 4\n7 8 9\n1 2 3 4\n5 6 8\n9 11 13\n9 10 11\n1 200 6\n600\n1 7 8\n"
// exit = 0
//
// rustc's default representation reorders a payload's fields by descending
// alignment so that padding is minimal, and every size, alignment and array
// stride a program reads follows from that order. This pins the order against
// rustc's answers for the shapes that exercise it — a plain padding case, a
// `u128` that maximises the alignment, a struct nested in a struct, a tuple
// struct, and a `#[repr(C)]` struct whose declaration order must not move — and
// then reads the fields back, because a layout that agrees on the size and puts
// the fields elsewhere is the worse failure of the two.
//
// The reads are what a stride bug moves: a `Vec` indexed at positions 1 and 2,
// and an array whose second element's nested field is read, put every field 8
// bytes out if `Padded` and `Nested` are laid out in declaration order. `Runs`
// is the second kind of guard, for the order itself: its `n` sits *after* a
// four-byte array in rustc's order, so a store of that array written as a word
// reaches into `n` — a field written before it in declaration order — and `n`
// reads 0 rather than 9. The size rows catch a wrong order; this row catches a
// wrong order that reads back at the wrong address.
//
// Gated by the declaration-order layout this build had before the order landed:
// `padded` reads `24 8` there, `wide` `48 16`, `tuple` `24 8`, and `runs` `16 4`.
// ---
struct Padded {
    small: u8,
    wide: u64,
    mid: u16,
}

struct Wide {
    tag: u8,
    wide: u128,
    mid: u16,
    small: u8,
}

struct Inner {
    x: u8,
    y: u32,
}

struct Nested {
    first: u8,
    inner: Inner,
    last: u64,
}

struct TupleStruct(u8, u64, u16);

struct Runs {
    n: u8,
    a: [u16; 3],
    k: u32,
}

#[repr(C)]
struct Cee {
    small: u8,
    wide: u64,
    mid: u16,
}

fn main() {
    println!("padded {} {}", core::mem::size_of::<Padded>(), core::mem::align_of::<Padded>());
    println!("wide {} {}", core::mem::size_of::<Wide>(), core::mem::align_of::<Wide>());
    println!("nested {} {}", core::mem::size_of::<Nested>(), core::mem::align_of::<Nested>());
    println!("tuple {} {}", core::mem::size_of::<TupleStruct>(), core::mem::align_of::<TupleStruct>());
    println!("cee {} {}", core::mem::size_of::<Cee>(), core::mem::align_of::<Cee>());
    println!("runs {} {}", core::mem::size_of::<Runs>(), core::mem::align_of::<Runs>());

    let p = Padded { small: 7, wide: 8, mid: 9 };
    println!("{} {} {}", p.small, p.wide, p.mid);
    let w = Wide { tag: 1, wide: 2, mid: 3, small: 4 };
    println!("{} {} {} {}", w.tag, w.wide, w.mid, w.small);
    let n = Nested { first: 5, inner: Inner { x: 6, y: 7 }, last: 8 };
    println!("{} {} {}", n.first, n.inner.x, n.last);
    let r = Runs { n: 9, a: [10, 11, 12], k: 13 };
    println!("{} {} {}", r.n, r.a[1], r.k);
    let t = TupleStruct(9, 10, 11);
    println!("{} {} {}", t.0, t.1, t.2);

    let v = vec![
        Padded { small: 1, wide: 100, mid: 2 },
        Padded { small: 3, wide: 200, mid: 4 },
        Padded { small: 5, wide: 300, mid: 6 },
    ];
    println!("{} {} {}", v[0].small, v[1].wide, v[2].mid);
    let mut sum = 0u64;
    for i in 0..3 {
        sum = sum + v[i].wide;
    }
    println!("{}", sum);

    let arr = [
        Nested { first: 1, inner: Inner { x: 2, y: 3 }, last: 4 },
        Nested { first: 5, inner: Inner { x: 6, y: 7 }, last: 8 },
    ];
    println!("{} {} {}", arr[0].first, arr[1].inner.y, arr[1].last);
}
