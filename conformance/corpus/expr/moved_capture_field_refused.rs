// kind = "refuse"
// code = "BUSTY002"
// stdout = "3\n"
// exit = 0
//
// A field moved out of a value a closure captured. rustc hands the environment to
// the call and the body owns the capture from there; this build passes the
// environment by address, so the field the body took is still the environment's to
// release and the buffer would be freed twice. Refused by name, on the same rule
// that refuses a field read of an owning value out of a place it cannot cut.
// ---
struct H {
    v: Vec<u8>,
}

fn main() {
    let h = H { v: vec![1u8; 3] };
    let f = move || {
        let v = h.v;
        v.len()
    };
    println!("{}", f());
}
