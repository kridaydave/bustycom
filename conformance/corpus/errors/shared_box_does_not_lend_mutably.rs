// kind = "error"
// code = "E0596"
//
// ---
// The refusal the mutable chain must keep: a `&Box<T>` is not a `&mut Box<T>`,
// so it lends no writable view of the pointee however many `Deref` steps the
// walk takes. `expr/mutable_box_lends_its_pointee.rs` is the shape that must
// build; a chain that answered every box the same way would compile this one and
// then write through a borrow the caller only promised to read.
struct Holder(Box<u32>);

fn bad(h: &Holder) -> &mut u32 {
    &mut h.0
}

fn main() {
    let h = Holder(Box::new(1u32));
    let r = bad(&h);
    *r += 1;
    println!("{}", h.0);
}
