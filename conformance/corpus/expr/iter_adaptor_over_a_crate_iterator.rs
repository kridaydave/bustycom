// kind = "pass"
// stdout = "item 7\nitem 8\nend\n"
// exit = 0
//
// An adaptor named as a *type* over an iterator the crate itself wrote:
// `Cloned<Bytes>` in a struct field, stepped with `next`. rustc reads the item
// from the source's own `impl Iterator for Bytes`, which binds `Item = &'a u8`,
// and `cloned` hands the value behind that reference — so the field's answer is
// `u8` and the loop prints the bytes, not their addresses. Before this, the name
// was refused as an adaptor "whose item this build cannot name from its
// arguments", because the item of a written type was read only for the two
// sequence types the floor ships.
// ---
struct Bytes<'a> {
    v: &'a [u8],
    i: usize,
}

impl<'a> Bytes<'a> {
    fn new(v: &'a [u8]) -> Bytes<'a> {
        Bytes { v: v, i: 0 }
    }
}

impl<'a> Iterator for Bytes<'a> {
    type Item = &'a u8;

    fn next(&mut self) -> Option<&'a u8> {
        if self.i >= self.v.len() {
            return None;
        }
        let x = &self.v[self.i];
        self.i += 1;
        Some(x)
    }
}

struct Reader<'a> {
    it: core::iter::Cloned<Bytes<'a>>,
}

fn main() {
    let data: &[u8] = &[7, 8];
    let mut r = Reader { it: Bytes::new(data).cloned() };
    while let Some(x) = r.it.next() {
        println!("item {}", x);
    }
    println!("end");
}
