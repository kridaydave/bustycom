// kind = "pass"
// stdout = "7\n8\n"
// exit = 0
//
// The alias path: `use core::ops;` then `impl ops::Index<usize> for S`, the same
// module `core_ops_index_impl_refused` writes by its full path. The qualifier is
// the imported alias, so both spellings name the one trait — the module decides,
// not the spelling — and both were a `refuse` while `Index` was not built.
//
// The trait is reached by the index expression alone: neither `ops` nor `Index`
// is in scope where `s[0]` is read, which is rustc's rule for an operator and the
// reason the lookup behind `x[i]` admits the trait where a written `x.index(i)`
// still needs the `use` (`items/core_ops_index_method_import_refused`).
// ---
use core::ops;

struct S(u8);

impl ops::Index<usize> for S {
    type Output = u8;
    fn index(&self, at: usize) -> &u8 {
        &self.0
    }
}

fn main() {
    println!("{}", S(7)[0]);
    let s = S(8);
    println!("{}", s[0]);
}
