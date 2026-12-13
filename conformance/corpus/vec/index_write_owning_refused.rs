// kind = "refuse"
// code = "BUSTY002"
// phrase = "writing a `S` that owns a buffer into an index"
// stdout = "1\n"
// exit = 0
// ---
// `v[0] = S { … }` where `S` holds a `String`: the value is copied into the slot
// and the temporary it was built in still owns the same text, so both the slot's
// release and the temporary's drop free it. Refused by name rather than lowered
// into a double free.
//
// The shape is older than the field-release: a struct holding a `Vec` double-freed
// here on master already (valgrind `Invalid free()`, rc 134), so the row pins a
// defect that only became reachable for a `String` field when the field's release
// started running. Writing a `String` or a `Vec` into a slot stays accepted, and
// so does an element that owns nothing — `expr::array_index_write_drops` pins the
// release order for that one.

struct S {
    name: String,
}

fn main() {
    let mut v: Vec<S> = Vec::new();
    v.push(S { name: String::from("first") });
    v[0] = S { name: String::from("second") };
    println!("{}", v.len());
}
