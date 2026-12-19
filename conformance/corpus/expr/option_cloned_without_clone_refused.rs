// kind = "error"
// code = "BUSTY002"
// rustc_codes = ["E0277"]
//
// The neighbour of `option_cloned_owns_its_item`: a pointee with no `Clone` to
// reach. Both compilers refuse it — rustc's `E0277` off `Option::<&T>::cloned`'s
// bound — and this build refuses by name at the `cloned`, so the adapter never
// falls back to copying the pointee's bytes out of the address the option holds.
// The codes differ (`BUSTY002` is the surface sentence, rustc's is the bound), and
// the header records both: a build that started compiling this program would have
// made two owners of `name`'s buffer, and a build that renamed the refusal without
// closing the bound still reads on the row.
// ---
struct NotClone {
    name: String,
}

struct Holder {
    held: Option<NotClone>,
}

impl Holder {
    fn held(&self) -> Option<&NotClone> {
        self.held.as_ref()
    }
}

fn main() {
    let holder = Holder { held: Some(NotClone { name: String::from("x") }) };
    let owned = holder.held().cloned();
    println!("{}", owned.is_some());
}
