// kind = "pass"
// stdout = "5\n"
// exit = 0
//
// `&Rc<Cell<T>>` deref-coerces to `&Cell<T>` at a call argument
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
    let rc = Rc::new(Cell::new(5u8));
    let v = cell_clone(&rc);
    println!("{}", v);
}
