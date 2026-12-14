// kind = "error"
// code = "E0277"
//
// A bound on an associated type keeps its *arguments*. `type Out: Carrier<u8>;`
// asks for `Carrier` at `u8`, and `Wide` implements only `Carrier<i64>`: rustc's
// E0277 on the impl that binds it. Reading the bound as the bare name `Carrier`
// would accept this program — the same defect as reading `T: Into<u8>` as
// `T: Into` — which is why the arguments are carried rather than dropped.
//
// `Carrier<i64> for Wide` is written above the impl so the only thing that can
// refuse the program is the mismatch of the argument: an empty world would refuse
// it for the wrong reason.
// ---
trait Carrier<K> {
    type Item;
}

trait Holder {
    type Out: Carrier<u8>;
}

struct Wide;

impl Carrier<i64> for Wide {
    type Item = i64;
}

struct H;

impl Holder for H {
    type Out = Wide;
}

fn main() {
    println!("hi");
}
