// kind = "error"
// code = "BUSTY006"
// rustc_code = "none"
//
// Two marks on one enum: rustc refuses with "multiple declared defaults" and no
// code at all, so this build carries `BUSTY006` for the sentence. The row above
// the mark rules — one variant marked, and that variant a unit one — is the row
// for a mark in the wrong place; this is the row for the same mark in the right
// place twice, which a derive that took the first match and stopped would answer
// without saying anything.
// ---
#[derive(Default)]
enum Level {
    #[default]
    Low,
    #[default]
    High,
}

fn main() {
    let _ = Level::default();
}
