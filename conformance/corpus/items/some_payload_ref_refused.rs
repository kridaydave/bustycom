// kind = "refuse"
// code = "BUSTY002"
// stdout = "5\n"
// exit = 0
// ---
// The `Some(ref x)` shape reads its payload out of an `Option` by tag, and a
// `ref` binding there would need the address of a payload inside a tagged value
// rather than of a field at a fixed offset — the option lowered here is a tag
// beside a payload, and only the binding walk for variants, structs and tuples
// carries a borrow. Refused by name while the `Some(x)` arm beside it binds by
// value.

fn main() {
    let o: Option<u8> = Some(5);
    match o {
        Some(ref x) => println!("{}", *x),
        None => println!("none"),
    }
}
