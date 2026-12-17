// A mutable walk of a sequence: `for x in &mut v`, `for x in &mut a` and the same
// two walks written `v.iter_mut()` / `a.iter_mut()`. rustc's item is `&mut T` — the
// element's own address in the sequence — so `*x = …` writes the storage the
// program still names after the loop, and every read below is of a value the loop
// wrote. The sequence is walked in declaration order, an empty one takes no turn, a
// `break` leaves the elements after it alone, and an element that owns a buffer
// (`String::push` through the item) or carries a `&mut self` method is written
// where it lives rather than through a copy.
struct Counter {
    n: i64,
    hits: i64,
}

impl Counter {
    fn bump(&mut self) {
        self.n = self.n + 1;
        self.hits = self.hits + 1;
    }
}

// A helper's `&mut` parameter: the walk is over the referent, and the caller's
// vector is what the writes reach.
fn double(xs: &mut Vec<i64>) {
    for x in xs.iter_mut() {
        *x = *x * 2;
    }
}

fn shift(xs: &mut [i64]) {
    for x in xs {
        *x = *x + 1;
    }
}

fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    for x in v.iter_mut() {
        println!("turn {}", *x);
        *x = *x * 10;
    }
    println!("{} {} {} {}", v[0], v[1], v[2], v.len());

    double(&mut v);
    println!("doubled {} {} {}", v[0], v[1], v[2]);

    let mut a = [1i64, 2, 3, 4];
    for x in &mut a {
        *x = *x + 100;
    }
    println!("{} {} {} {}", a[0], a[1], a[2], a[3]);

    let mut b = [0u8; 3];
    let mut seen = 0u32;
    for x in b.iter_mut() {
        *x = seen as u8 + 1;
        seen = seen + 1;
    }
    println!("{} {} {} seen {}", b[0], b[1], b[2], seen);

    let mut part = [10i64, 20, 30];
    shift(&mut part);
    println!("shifted {} {} {}", part[0], part[1], part[2]);

    let mut strings: Vec<String> = Vec::new();
    strings.push(String::from("a"));
    strings.push(String::from("b"));
    for s in strings.iter_mut() {
        s.push('!');
    }
    println!("{} {}", strings[0], strings[1]);

    let mut cs: Vec<Counter> = Vec::new();
    cs.push(Counter { n: 0, hits: 0 });
    cs.push(Counter { n: 10, hits: 0 });
    for c in &mut cs {
        c.bump();
        c.bump();
    }
    println!("{} {} {} {}", cs[0].n, cs[0].hits, cs[1].n, cs[1].hits);

    let mut empty: Vec<i64> = Vec::new();
    let mut turns = 0;
    for x in &mut empty {
        *x = 7;
        turns = turns + 1;
    }
    println!("empty {} {}", turns, empty.len());

    let mut e: [u8; 0] = [];
    let mut no_turns = 0;
    for x in &mut e {
        *x = 1;
        no_turns = no_turns + 1;
    }
    println!("none {} {}", no_turns, e.len());

    let mut late = [7i64, 8, 9];
    for x in late.iter_mut() {
        if *x == 8 {
            break;
        }
        *x = 0;
    }
    println!("break {} {} {}", late[0], late[1], late[2]);
}
