// kind = "pass"
// stdout = "8 0 7 0 true\n"
// exit = 0
// ---
// `Box<Z>` for a zero-sized `Z` is a box of nothing that still has an address:
// one word like every box, no bytes behind it, and the dereference reads the
// value that has none. The `#[repr(align(8))]` case is the one the address can be
// checked on — it must be aligned even though no block was allocated for it.
struct Marker;

#[repr(align(8))]
struct Aligned;

struct Holder {
    tag: u8,
    marker: Box<Marker>,
}

fn main() {
    let boxed: Box<Marker> = Box::new(Marker);
    let inner: &Marker = &*boxed;
    let holder = Holder { tag: 7, marker: Box::new(Marker) };
    let aligned = Box::new(Aligned);
    let address = Box::into_raw(aligned) as usize;
    println!(
        "{} {} {} {} {}",
        std::mem::size_of::<Box<Marker>>(),
        std::mem::size_of_val(inner),
        holder.tag,
        std::mem::size_of_val(&*holder.marker),
        address % 8 == 0
    );
}
