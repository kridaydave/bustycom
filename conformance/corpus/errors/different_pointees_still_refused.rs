// kind = "error"
// code = "E0308"
//
// ---
// The two-spellings rule must still refuse two *different* pointees: the field hands
// the body's own `T`, the signature asks for `String`, and unifying the spellings
// must not turn that into a fit.
use std::rc::Rc;

struct Holder<T> {
    inner: Rc<Vec<T>>,
}

impl<T> Holder<T> {
    fn wrong(&mut self) -> Option<&mut Vec<String>> {
        Rc::get_mut(&mut self.inner)
    }
}

fn main() {
    let mut holder: Holder<u32> = Holder { inner: Rc::new(vec![1u32]) };
    println!("{:?}", holder.wrong().map(|v| v.len()));
}
