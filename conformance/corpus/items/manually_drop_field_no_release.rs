// kind = "pass"
// stdout = "9 8\ndrop 9\ndone\n"
// exit = 0
//
// The wrapper as a struct field, beside a plain one: the holder's end of scope
// releases the plain field and not the wrapped one, and the wrapper is laid out as
// its payload (`8` bytes for an `i64`). A wrapper whose payload the owner's glue
// walked would print `drop 1` as well, because the release reaches the field's own
// type through the holder's layout and nothing there knows the wrapper declined it.
// ---
use core::mem::ManuallyDrop;

struct Noisy(i64);

impl Drop for Noisy {
    fn drop(&mut self) {
        println!("drop {}", self.0);
    }
}

struct Holder {
    kept: ManuallyDrop<Noisy>,
    plain: Noisy,
}

fn main() {
    {
        let holder = Holder { kept: ManuallyDrop::new(Noisy(1)), plain: Noisy(9) };
        println!("{} {}", holder.plain.0, core::mem::size_of::<ManuallyDrop<Noisy>>());
    }
    println!("done");
}
