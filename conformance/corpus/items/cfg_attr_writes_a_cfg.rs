// kind = "pass"
// stdout = "4 4\n"
// exit = 0
//
// A `#[cfg]` written inside a `cfg_attr` is a decision, not an attribute: rustc
// expands the meta-attribute first and then judges the `cfg` it produced. The
// first item's predicate holds and its `cfg(any())` does not, so `dead` does not
// exist — and it names a binding that does not either, so a build that kept it
// fails on the name instead of passing quietly. The second item's predicate never
// holds, so nothing is written and `alive` is compiled as it stands.
//
// The `repr` is the third answer: on an item this build honours it, so `W` is its
// one `u32` and the attribute is not a refusal.
// ---
#[cfg_attr(all(), cfg(any()))]
fn dead() {
    missing_on_this_host();
}

#[cfg_attr(any(), cfg(any()))]
fn alive() -> u32 {
    4
}

#[cfg_attr(all(), repr(transparent))]
struct W(u32);

fn main() {
    println!("{} {}", alive(), core::mem::size_of::<W>());
}
