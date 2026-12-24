// kind = "pass"
// stdout = "9\n5\n"
// exit = 0
//
// `flatten` over items that are not a `Vec` themselves but have their own
// `IntoIterator` impl: each item is walked through its `into_iter()` (the
// `proc_macro2::TokenStream` shape, and the generic-parameter chain below).
// ---
struct Stream {
    inner: Vec<u32>,
}

impl IntoIterator for Stream {
    type Item = u32;
    type IntoIter = std::vec::IntoIter<u32>;

    fn into_iter(self) -> Self::IntoIter {
        self.inner.into_iter()
    }
}

fn total<I: IntoIterator<Item = Stream>>(streams: I) -> u32 {
    let mut n = 0u32;
    for v in streams.into_iter().flatten() {
        n += v;
    }
    n
}

fn main() {
    let s = vec![Stream { inner: vec![1u32, 2, 3] }, Stream { inner: vec![4u32, 5] }];
    let flat: Vec<u32> = s.into_iter().flatten().collect();
    println!("{}", total(vec![Stream { inner: vec![4u32, 5] }]));
    println!("{}", flat.len());
}
