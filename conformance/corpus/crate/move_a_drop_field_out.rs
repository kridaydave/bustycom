// kind = "refuse"
// stdout = "ok\n"
// exit = 0
// code = "BUSTY002"
//
// Moving a field whose type has a `Drop` out of a struct that does not is legal in
// rustc and refused here: `cut_from_place` asks `adt_cut_from_place` of the
// *field's* type, and that answers false for every type with a `Drop`, because a
// moved field is emptied and its glue must then release nothing.
//
// This is the wall behind `BufReader::into_inner`, whose body is `self.inner`: it
// compiles for a reader with no `Drop` and refuses for `File`, which is the reader
// every caller has. Pinned here so the reduction travels with the wall — clearing
// it needs per-field drop flags, not a patch to that body.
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
