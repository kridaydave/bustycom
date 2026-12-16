// kind = "pass"
// stdout = "4 7 2 2\n4 7\n"
// exit = 0
// ---
// The accept direction of the exclusive-borrow rule: every shared reference is
// `Copy`, so an impl of a trait whose supertrait is `Copy` is a promise rustc and
// this build both keep. `&u8`, `&S`, `&str`, `&dyn Shape` and `Option<&u8>` are the
// spellings a narrowing of the rule would refuse first, and none of them may move.
trait Num: Copy {}

trait Shape {
    fn sides(&self) -> u8;
}

struct Square;

impl Shape for Square {
    fn sides(&self) -> u8 {
        4
    }
}

struct Named {
    n: u8,
}

impl Num for &'static u8 {}
impl Num for &'static Named {}
impl Num for &'static str {}
impl Num for &'static dyn Shape {}
impl Num for Option<&'static u8> {}

fn main() {
    let square = Square;
    let n = 7u8;
    let shared: &u8 = &n;
    let named = Named { n: 2 };
    let text: &str = "ab";
    let object: &dyn Shape = &square;
    let maybe: Option<&u8> = Some(&n);
    println!("{} {} {} {}", square.sides(), *shared, named.n, text.len());
    println!("{} {}", object.sides(), maybe.unwrap());
}
