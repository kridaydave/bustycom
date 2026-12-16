// kind = "error"
// code = "BUSTY002"
// rustc_code = "none"
// notes = "rustc refuses with `the `repr(C)` attribute cannot be used on statements` and no code; this build refuses with BUSTY002 and names the attribute, so neither compiles the program and neither miscompiles it"
//
// A `repr` changes a layout wherever it is legal, so it is not a lint level and a
// statement that carries one is refused by the attribute's own name. This is the row
// that stops the inert-lint table from becoming a licence for every attribute: drop
// this one and the build compiles a program rustc rejects.
// ---
fn main() {
    #[repr(C)]
    let y = 1;
    println!("{}", y);
}
