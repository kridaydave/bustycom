// kind = "pass"
// stdout = "101 2 103 len 3\na! b!\n2 2 12 2\nnone 0\n"
// exit = 0
//
// `v.iter_mut()` and `for x in &mut v` hand the element's address, so a write
// through the item is a write into the vector's buffer: the reads after each loop
// see it, and the vector is still usable and still its own length. The element
// kinds are the ones a copy cannot stand in for — a `String` grown through the
// reference (`s.push('!')` reaches the vector's own element, and the buffer the
// element owns) and a struct mutated by a `&mut self` method through the item.
// A `continue` skips only its own element's write, and an empty vector runs no
// turn.
// ---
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

fn main() {
    let mut v: Vec<i64> = Vec::new();
    v.push(1);
    v.push(2);
    v.push(3);
    for x in v.iter_mut() {
        if *x == 2 {
            continue;
        }
        *x = *x + 100;
    }
    println!("{} {} {} len {}", v[0], v[1], v[2], v.len());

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

    let mut none: Vec<i64> = Vec::new();
    for x in none.iter_mut() {
        *x = 1;
    }
    println!("none {}", none.len());
}
