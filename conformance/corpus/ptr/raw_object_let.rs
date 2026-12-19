// kind = "pass"
// stdout = "7\n"
// exit = 0
//
// `let p: *const dyn Trait = &value;` — a raw pointer to a trait object built
// from a borrow of a concrete value. rustc unsizes the borrow to `&dyn Trait`
// and coerces that to the raw pointer, so the pair is the value's address beside
// `Thing`'s table.
//
// This refused as `E0308 expected *const &dyn {trait}, found &Thing` until the
// raw pointer to an object was a type of its own: `ElemTy` had no arm for an
// object as a *pointee*, so the pointer's element was the reference spelling of
// one and the mismatch named a type no program writes. `anyhow`'s
// `src/error.rs:761` is this shape — `NonNull::new_unchecked(ptr::addr_of!(…)
// .cast_mut())` at a `*mut dyn StdError + Send + Sync`, where rustc's coercion
// builds the table.
// ---
trait Trait {
    fn get(&self) -> i32;
}

struct Thing(i32);

impl Trait for Thing {
    fn get(&self) -> i32 {
        self.0
    }
}

fn main() {
    let value = Thing(7);
    let p: *const dyn Trait = &value;
    let n = unsafe { (*p).get() };
    println!("{n}");
}
