// kind = "pass"
// stdout = "3 1\n"
// exit = 0
// ---
#[derive(Clone, Copy, PartialEq)]
enum NfaState { End, Start, Other }

const NFA_STATES: &[NfaState] = &[NfaState::End, NfaState::Start, NfaState::Other];

fn main() {
    let mut starts = 0;
    let mut all = 0;
    for &state in NFA_STATES {
        all += 1;
        if state == NfaState::Start {
            starts += 1;
        }
    }
    println!("{} {}", all, starts);
}
