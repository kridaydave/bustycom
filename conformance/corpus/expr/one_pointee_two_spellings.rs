// kind = "pass"
// stdout = "Some(2)\nSome(1)\n"
// exit = 0
// ---
// One pointee written two ways is one reference: a field read through `&mut W<T>`
// hands `&mut Rc<Vec<T>>` written as a pointee row, while the instantiation's
// `Rc::get_mut` expects the same pointee written inline as `ElemTy::Vec(row)`.
// `unify` compared the spellings; it now unifies the pointees.
use std::rc::Rc;

struct Holder<T> {
    inner: Rc<Vec<T>>,
}

struct HolderMut<'a, T> {
    inner: &'a mut Vec<T>,
}

impl<T> Holder<T> {
    fn get_mut(&mut self) -> Option<HolderMut<T>> {
        let inner = Rc::get_mut(&mut self.inner)?;
        Some(HolderMut { inner })
    }
}

impl<T> HolderMut<'_, T> {
    fn len(&self) -> usize {
        self.inner.len()
    }
}

fn main() {
    let mut holder: Holder<u32> = Holder { inner: Rc::new(vec![1u32, 2]) };
    println!("{:?}", holder.get_mut().map(|m| m.len()));
    let mut words: Holder<String> = Holder { inner: Rc::new(vec![String::from("a")]) };
    println!("{:?}", words.get_mut().map(|m| m.len()));
}
