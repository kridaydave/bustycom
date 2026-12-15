// kind = "pass"
// stdout = "60 0 60 60 3 9\n"
// exit = 0
//
// `core::slice::Iter` is a type a program can name, hold in a struct field, hand
// to a function and step — the shape both demanding crates write (`RcVec::iter`
// returns one; syn's `Punctuated` keeps one beside an `Option`'s iterator).
// Six numbers separate the paths: the sum a hand-written `loop` reads, the `len`
// that must reach nought once the walk is spent (a cursor that never advanced, or
// one whose `len` ignored its offset, prints something else), the same sum through
// a `&mut Iter` parameter, the sum a struct's forwarding `next` reads, how many
// turns that took, and an array's elements through the same type at another
// width. A compiler that answered `.iter()` with a copy of the sequence would
// pass the sums and fail to name the type at all.
// ---
struct Pairs<'a> {
    inner: core::slice::Iter<'a, u32>,
    seen: u32,
}

impl<'a> Pairs<'a> {
    fn new(inner: core::slice::Iter<'a, u32>) -> Pairs<'a> {
        Pairs { inner, seen: 0 }
    }

    fn next(&mut self) -> Option<&'a u32> {
        self.seen += 1;
        self.inner.next()
    }
}

fn total(it: &mut core::slice::Iter<u32>) -> u32 {
    let mut sum = 0u32;
    while it.len() > 0 {
        sum += *it.next().unwrap();
    }
    sum
}

fn view(items: &Vec<u32>) -> core::slice::Iter<u32> {
    items.iter()
}

fn main() {
    let v = vec![10u32, 20, 30];

    let mut walked: core::slice::Iter<u32> = v.iter();
    let mut stepped = 0u32;
    loop {
        match walked.next() {
            Some(x) => stepped += *x,
            None => break,
        }
    }
    let left = walked.len();

    let forwarded = total(&mut view(&v));

    let mut pairs = Pairs::new(v.iter());
    let mut via_field = 0u32;
    let mut turns = 0u32;
    loop {
        match pairs.next() {
            Some(x) => {
                via_field += *x;
                turns += 1;
            }
            None => break,
        }
    }

    let arr = vec![4u32, 5];
    let mut seen = 0u32;
    for x in view(&arr) {
        seen += *x;
    }

    println!("{} {} {} {} {} {}", stepped, left, forwarded, via_field, turns, seen);
}
