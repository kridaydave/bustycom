// kind = "pass"
// stdout = "call 6\nfor 6\nbound 6\n"
// exit = 0
//
// `impl IntoIterator for &Bag`: the impl is a method set of the *reference*, so
// `(&bag).into_iter()` is its `into_iter` and `for x in &bag` is a loop over what
// that call answers. Both were asked of the pointee instead — the method call was
// E0599 "no method named `into_iter` found for struct `Bag`", the loop was a
// by-name surface refusal — and a bound on `&Bag` erased the reference before it
// was judged, so `walk(&b)` was E0277 for an impl the crate had written.
// ---
struct Bag {
    v: Vec<u32>,
}

struct BagIter<'a> {
    bag: &'a Bag,
    at: usize,
}

impl<'a> Iterator for BagIter<'a> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        if self.at >= self.bag.v.len() {
            return None;
        }
        let out = self.bag.v[self.at];
        self.at += 1;
        Some(out)
    }
}

impl<'a> IntoIterator for &'a Bag {
    type Item = u32;
    type IntoIter = BagIter<'a>;

    fn into_iter(self) -> BagIter<'a> {
        BagIter { bag: self, at: 0 }
    }
}

fn walk<I: IntoIterator<Item = u32>>(it: I) -> u32 {
    let mut total = 0;
    for x in it {
        total += x;
    }
    total
}

fn main() {
    let b = Bag { v: vec![1u32, 2, 3] };
    let mut it = (&b).into_iter();
    let mut call = 0;
    loop {
        match it.next() {
            Some(v) => call += v,
            None => break,
        }
    }
    println!("call {}", call);
    let mut by_loop = 0;
    for x in &b {
        by_loop += x;
    }
    println!("for {}", by_loop);
    println!("bound {}", walk(&b));
}
