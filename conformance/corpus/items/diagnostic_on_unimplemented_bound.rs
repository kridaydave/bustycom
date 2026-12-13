// kind = "error"
// code = "E0277"
// rustc_code = "E0277"
//
// The half of `#[diagnostic::on_unimplemented(...)]` that decides what a reader
// sees: a *failed bound* on the trait prints the declaration's own text. The trait
// below is serde_core's shape — a `message` naming `{Self}` and a declared
// parameter, a `label`, and a `note` — and `put::<u64, Slot>` breaks it.
//
// This row pins the verdict rather than the sentence: an unmet bound is `E0277`
// before and after the payload is applied, the program is refused by both
// compilers, and nothing about it ran. What changed is the text — rustc prints
// "`Slot` cannot carry a `u64`" and so does this build, where it printed the
// generic "the trait bound `Slot: Carrier<u64>` is not satisfied" — and that is
// pinned by `a_failed_bound_prints_the_traits_own_on_unimplemented_text` in
// `busty-driver`, because a corpus row compares codes and output, not prose.
//
// The pass case beside this one (`corpus/items/diagnostic_on_unimplemented.rs`)
// holds the other direction: the same attribute on traits whose bounds all hold
// changes no output, because the payload is text and text decides no program.
// ---
#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot carry a `{K}`",
    label = "`{Self}` is not a carrier for `{K}`",
    note = "a `{K}` is the parameter this trait is written for",
)]
pub trait Carrier<K> {
    fn carry(&self) -> u8;
}

pub struct Slot {
    pub n: u64,
}

fn put<K, C: Carrier<K>>(c: C) -> u8 {
    c.carry()
}

fn main() {
    println!("{}", put::<u64, Slot>(Slot { n: 1 }));
}
