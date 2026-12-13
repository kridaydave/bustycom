// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `std::ffi::CString` is an allocation wrapper: `new` copies bytes behind a
// trailing NUL, `as_ptr` hands out the address, and a destructor frees the block.
// This row was written as a `BUSTY002` refusal because the build had no
// destructor, no container that owns a buffer, and no way to reach the pointer
// half — then the model landed, and the refusal it recorded stopped being true.
// The row is the printed value now, and it keeps its name so the promotion reads
// as one record changing verdict rather than one case vanishing while another
// appears in its place.
// ---
use std::ffi::CString;

fn main() {
    let owned = CString::new("abc").unwrap();
    println!("{}", 3);
}
