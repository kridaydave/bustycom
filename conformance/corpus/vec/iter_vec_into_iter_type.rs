// kind = "pass"
// stdout = "60 0 9 10\n"
// exit = 0
//
// `alloc::vec::IntoIter<T>`: the owned walk of a vector, as a type a program can
// name, bind, hand to a function and step — `RcVecIntoIter` and syn's `IntoPairs`
// both keep one in a field and call `next` through it.
//
// The four numbers separate the paths. `stepped` is a hand-written
// `loop { match it.next() }` over an annotated binding, `left` the `len` that must
// reach nought once it is spent, `via_method` the same walk where a method's
// *return type* is what names the iterator (`fn into_iter(self) -> vec::IntoIter<T>`,
// which is proc-macro2's `Punctuated::into_iter`), and `turns` a `for` loop over
// one. A compiler that answered `into_iter()` with the vector itself would pass
// every sum and fail to name the type; one that handed the buffer to two owners
// aborts here after printing.
// ---
extern crate alloc;

fn drain(mut it: alloc::vec::IntoIter<u32>) -> u32 {
    let mut sum = 0u32;
    while it.len() > 0 {
        sum += it.next().unwrap();
    }
    sum
}

struct Holder {
    items: Vec<u32>,
}

impl Holder {
    fn into_iter(self) -> alloc::vec::IntoIter<u32> {
        let mut elements: Vec<u32> = Vec::new();
        for x in self.items {
            elements.push(x);
        }
        elements.into_iter()
    }
}

fn main() {
    let v = vec![10u32, 20, 30];
    let mut it: alloc::vec::IntoIter<u32> = v.into_iter();
    let mut stepped = 0u32;
    loop {
        match it.next() {
            Some(x) => stepped += x,
            None => break,
        }
    }
    let left = it.len();

    let h = Holder { items: vec![4u32, 5] };
    let via_method = drain(h.into_iter());

    let source = vec![1u32, 2, 3, 4];
    let fourth: alloc::vec::IntoIter<u32> = source.into_iter();
    let mut turns = 0u32;
    for x in fourth {
        turns += x;
    }

    println!("{} {} {} {}", stepped, left, via_method, turns);
}
