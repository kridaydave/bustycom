//! A second fixture crate root: a derive that asks for a refused API and *then*
//! answers with a complete expansion.
//!
//! It is a file of its own rather than one more derive in `src/lib.rs` because
//! `compiler/slice/macro-host-cost.json` pins that crate's sha256 as the fixture
//! its hosting numbers were measured on — a derived artifact a branch may not
//! rewrite — and this derive is about the refusal path, not about what an
//! expansion costs.
//!
//! The property it proves: the host's refusal is carried by a marker, not by an
//! unwind, so the expansion is allowed to finish. `Ident::new` on a non-ASCII name
//! is refused by this host; the default it answers with is read back here, so a
//! second panic at that lookup would show up as a crash; and the tokens the macro
//! goes on to return are a complete, compilable `main`, so an emitted expansion
//! would build and run instead of refusing.

use proc_macro::{Ident, Span, TokenStream};

#[proc_macro_derive(Completes)]
pub fn completes(_input: TokenStream) -> TokenStream {
    let ident = Ident::new("café", Span::call_site());
    let spelled = ident.to_string();
    format!("fn main() {{ println!(\"hello from Completes ({})\"); }}", spelled.len())
        .parse()
        .expect("the derive's own output parses")
}
