// kind = "pass"
// stdout = "ok\n"
// exit = 0
//
// Moving a field whose type has a `Drop` out of a struct that does not is legal in
// rustc. This build used to refuse it: `cut_from_place` asked `adt_cut_from_place`
// of the *field's* type, and that answers false for every type with a `Drop`,
// because a moved field was emptied and its glue had to release nothing from the
// zeros.
//
// This is the wall behind `BufReader::into_inner`, whose body is `self.inner`: it
// compiled for a reader with no `Drop` and refused for `File`, which is the reader
// every caller has. The pin was written to travel with the wall, and the repair it
// named is the repair it got — a moved field now carries its own runtime flag, so
// the parent's release walks the fields the move did not take and skips the one it
// did, instead of needing the zeros to be inert.
// ---
use std::fs::File;

struct Holder {
    file: File,
    tag: u8,
}

fn take(h: Holder) -> File {
    h.file
}

fn main() {
    let opened = File::open("/dev/null");
    let file = match opened {
        Ok(found) => found,
        Err(_) => return,
    };
    let holder = Holder { file, tag: 1 };
    let got = take(holder);
    let _ = got;
    println!("ok");
}
