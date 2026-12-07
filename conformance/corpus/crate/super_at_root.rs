// kind = "error"
// code = "E0433"
//
// `pub(super)` on an item of the crate root names a parent that does not exist:
// `E0433`, "too many leading `super` keywords".
// ---
pub(super) fn f() {}

fn main() {
    f();
}
