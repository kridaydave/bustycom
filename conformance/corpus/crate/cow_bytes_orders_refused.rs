// kind = "refuse"
// stdout = "true\n"
// exit = 0
// code = "BUSTY002"
//
// A `Cow<[u8]>` ordered against another. rustc builds it — `Ord for Cow` where
// `B: Ord` orders the two byte runs — and this build compares them for equality
// only, so the refusal names the ordering and the pair rather than claiming the
// library has no `PartialOrd` impl, which is not true.
// ---
use std::borrow::Cow;

fn main() {
    let a: Cow<[u8]> = Cow::Borrowed(b"ab");
    let b: Cow<[u8]> = Cow::Borrowed(b"ac");
    println!("{}", a < b);
}
