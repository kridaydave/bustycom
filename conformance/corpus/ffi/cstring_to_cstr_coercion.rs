// kind = "pass"
// stdout = "len=5 first=104 direct=5\nheld=4 first=104\ntotal=532\n"
// exit = 0
// ---
// `&CString` where a `&CStr` is wanted is rustc's `Deref`
// (`impl Deref for CString { type Target = CStr; }`). The pair a `&CStr` is —
// the payload's block beside its length including the terminator — is built
// where the coercion is asked, so a call argument, a `let` annotation and an
// `impl` method that returns `&CStr` all read the same bytes rustc reads.
// quote 1.0.47 writes it at `to_tokens.rs:237-241`:
// `impl ToTokens for CString { fn to_tokens(&self, tokens) { tokens.append(Literal::c_string(self)) } }`.
use std::ffi::{CStr, CString};

fn first(s: &CStr) -> u8 {
    s.to_bytes()[0]
}

fn length(s: &CStr) -> usize {
    s.to_bytes().len()
}

trait View {
    fn view(&self) -> &CStr;
}

struct Holder {
    text: CString,
}

impl View for Holder {
    fn view(&self) -> &CStr {
        &self.text
    }
}

fn main() {
    let c = CString::new("hello").unwrap();
    let direct: &CStr = &c;
    println!("len={} first={} direct={}", length(&c), first(&c), length(direct));
    let h = Holder { text: CString::new("held").unwrap() };
    println!("held={} first={}", length(h.view()), first(h.view()));
    let mut total = 0usize;
    for b in c.to_bytes() {
        total += *b as usize;
    }
    println!("total={}", total);
}
