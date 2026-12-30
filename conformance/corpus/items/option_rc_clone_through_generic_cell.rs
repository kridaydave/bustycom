// kind = "pass"
// stdout = "true\n"
// exit = 0
//
// `Option<Rc<Cell<u8>>>` cloned through a generic `T: Clone` binding inside
// `Cell::take` (syn's `cell_clone<T: Default + Clone>` in `parse.rs:428`): the
// impl instantiation for `Option<T>` must keep `Rc<u8>` as a settled
// instantiation rather than turning it into an open application, and
// `Option`'s payload substitution must settle an application before naming the
// element. This build left `Option<{type parameter}>` in the body.
// ---
use std::cell::Cell;
use std::rc::Rc;

fn cell_clone<T: Default + Clone>(cell: &Cell<T>) -> T {
    let prev = cell.take();
    let ret = prev.clone();
    cell.set(prev);
    ret
}

fn main() {
    let c: Cell<Option<Rc<Cell<u8>>>> = Cell::new(Some(Rc::new(Cell::new(1u8))));
    let v = cell_clone(&c);
    println!("{}", v.is_some());
}
