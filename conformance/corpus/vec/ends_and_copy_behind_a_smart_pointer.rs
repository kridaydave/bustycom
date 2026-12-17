// kind = "pass"
// stdout = "3 4 3 3\n"
// exit = 0
//
// `self.bytes.first()`, `self.bytes.last()` and `self.bytes.to_vec()` where the
// field is an `Rc<Vec<u8>>`: `first`/`last`/`to_vec` read the pair a place already
// is, and the place here is the pointee's — named through the pointer's own word,
// the same place `(*self.bytes).first()` reads. A `Vec` view answers these three
// from `whole_sequence_call`, which is the arm a plain `Vec` receiver uses; asking
// `slice_sequence_call` of it answers nothing, because that one keys on
// `Ty::Slice`, and the names stayed an `E0599` for methods rustc finds.
// ---
use std::rc::Rc;

struct Held {
    bytes: Rc<Vec<u8>>,
}

impl Held {
    fn ends(&self) -> (u8, u8) {
        (*self.bytes.first().unwrap(), *self.bytes.last().unwrap())
    }

    fn copy(&self) -> Vec<u8> {
        self.bytes.to_vec()
    }
}

fn main() {
    let held = Held { bytes: Rc::new(vec![3u8, 1, 4]) };
    let (first, last) = held.ends();
    let copy = held.copy();
    println!("{} {} {} {}", first, last, copy.len(), held.bytes.len());
}
