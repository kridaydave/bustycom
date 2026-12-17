// kind = "pass"
// stdout = "3\n"
// exit = 0
//
// `::std::vec::Vec<u8>`: a path that starts at a crate root and is *applied to
// arguments*. Both front ends used to refuse any leading `::` that carried an
// argument list, so the shape a `$crate` path expands to in a dependency's macro
// (`::serde_core::__private::Result<…>`) was "a type this build does not
// implement" at every site that named it.
// ---
fn grown() -> ::std::vec::Vec<u8> {
    let mut v: ::std::vec::Vec<u8> = Vec::new();
    v.push(1);
    v.push(2);
    v
}

fn main() {
    println!("{}", grown().len() + 1);
}
