// kind = "error"
// code = "E0206"
// rustc_codes = ["E0117", "E0206"]
//
// rustc refuses `impl Copy for [u8]` twice: the trait is foreign and so is the
// subject (E0117), and a slice has no size, so it has no values to copy (E0206).
// This build models both rules and emits the second, under the code the refusal
// table beside it has always pinned; the first is the divergence recorded above.
//
// The list is the reason this case exists. Coherence deliberately stands aside for
// an unsized `Copy` subject so a reader meets the sharper sentence — the one that
// names the construct rather than the crate boundary — and a refusal table that
// asserts exactly one diagnostic per case, which is where a derived cascade would
// otherwise read as coverage, is not a rule to relax for a second code. A prose
// sentence saying so would go stale in silence. A list that moved fails the row.
// ---
impl Copy for [u8] {}

fn main() {}
