// kind = "pass"
// stdout = "2 10 20\n30\n"
// exit = 0
//
// `Extend` handing its walk straight to the `Vec` it holds — the body
// `proc-macro2`'s `RcVecBuilder::extend` writes, `self.inner.extend(iter)` with
// the bound `I: IntoIterator` over the builder's own item. This item holds no
// other vector statement,
// so the capacity check `extend` emits is the only thing that asks for the
// `busty_panic_capacity` helper: a module that left the helper out failed to link
// (`undefined reference to busty_panic_capacity`) rather than printing the totals.
// ---
struct Store {
    items: Vec<i64>,
}

impl Extend<i64> for Store {
    fn extend<I: IntoIterator<Item = i64>>(&mut self, it: I) {
        self.items.extend(it);
    }
}

fn main() {
    let mut store = Store { items: Vec::new() };
    store.extend(vec![10i64, 20]);
    println!("{} {} {}", store.items.len(), store.items[0], store.items[1]);
    println!("{}", store.items[0] + store.items[1]);
}
