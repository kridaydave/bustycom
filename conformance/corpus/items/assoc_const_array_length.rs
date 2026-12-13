// kind = "pass"
// stdout = "8 3 8 3\n"
// exit = 0
//
// A table whose length is its own constant: `Self::NUM * 2` states how wide the
// array is, and the `if Self::COMPRESS` form is the same length with a build
// switch in front of it, which is how a crate ships two table shapes from one
// declaration. The length in a `const fn` body is folded the same way, from the
// impl's own constants rather than from a path the folder can read alone.
// ---
struct Table {
    data: [u64; Self::NUM * 2],
}

impl Table {
    const NUM: usize = 4;

    const fn new() -> Self {
        let mut data = [0; Self::NUM * 2];
        let mut i = 0;
        while i < Self::NUM {
            data[i] = (i as u64) * 2;
            i += 1;
        }
        Table { data }
    }
}

struct Switched {
    data: [u64; if Self::COMPRESS { 0 } else { Self::NUM * 2 }],
}

impl Switched {
    const COMPRESS: bool = false;
    const NUM: usize = 4;

    const fn new() -> Self {
        let mut data = [0; if Self::COMPRESS { 0 } else { Self::NUM * 2 }];
        let mut i = 0;
        while i < Self::NUM {
            data[i] = (i as u64) * 2;
            i += 1;
        }
        Switched { data }
    }
}

fn main() {
    let t = Table::new();
    let s = Switched::new();
    println!("{} {} {} {}", t.data.len(), t.data[3] / 2, s.data.len(), s.data[3] / 2);
}
