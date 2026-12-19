// kind = "pass"
// stdout = "false\ntrue\n"
// exit = 0
//
// `csv 1.4.0`'s `PartialEq for ByteRecord`, reduced: two walks the crate wrote
// itself, zipped. `self.iter()` answers the crate's own iterator — not a
// `slice::Iter` and not a `vec::IntoIter` — and `zip` takes its right-hand side
// through `IntoIterator`, so the argument is a sequence value the sequence model
// had no rule for. The answer is the pairing, printed per record: `a == b` is
// false at the third field and `a == c` is true, so a `zip` that dropped the
// right side or compared the wrong items prints the same word twice.
// ---
struct Rec<'a> {
    v: &'a [u8],
}

struct It<'a> {
    v: &'a [u8],
    i: usize,
}

impl<'a> Rec<'a> {
    fn new(v: &'a [u8]) -> Rec<'a> {
        Rec { v: v }
    }

    fn iter(&self) -> It<'a> {
        It { v: self.v, i: 0 }
    }

    fn len(&self) -> usize {
        self.v.len()
    }
}

impl<'a> Iterator for It<'a> {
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

impl<'a> PartialEq for Rec<'a> {
    fn eq(&self, other: &Rec<'a>) -> bool {
        if self.len() != other.len() {
            return false;
        }
        self.iter().zip(other.iter()).all(|e| e.0 == e.1)
    }
}

fn main() {
    let a = Rec::new(&[1, 2, 3]);
    let b = Rec::new(&[1, 2, 4]);
    let c = Rec::new(&[1, 2, 3]);
    println!("{}", a == b);
    println!("{}", a == c);
}
