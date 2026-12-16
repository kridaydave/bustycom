// kind = "error"
// code = "E0206"
// rustc_codes = ["E0117", "E0206"]
//
// An object type has no size of its own, so `impl Copy for dyn std::fmt::Debug`
// has nothing to copy (E0206), and its principal trait is foreign, so the subject
// is foreign too (E0117). The principal trait is what decides the second one: the
// same impl for a *local* trait draws E0206 alone, in rustc and here.
//
// This build emits E0206; the list above is rustc's whole answer.
// ---
impl Copy for dyn std::fmt::Debug {}

fn main() {}
