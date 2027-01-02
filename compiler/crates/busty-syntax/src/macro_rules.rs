//! `macro_rules!`: matchers, transcribers, repetition, and a bound.
//!
//! A `macro_rules!` definition is a list of arms, each a matcher token stream and
//! a transcriber token stream. This module matches an invocation's tokens against
//! each arm in turn and writes the transcriber out with the metavariables it
//! bound, which is exactly rustc's shape: expansion is over token trees, so the
//! result is tokens that the front end parses again as the item, statement or
//! expression the invocation stood for.
//!
//! What it implements, and what it does not:
//!
//! - **Fragments**: `expr`, `ty`, `ident`, `pat`, `literal`, `tt`, `path`,
//!   `lifetime`, `item`, `meta`, `vis` and `block`. Every other specifier (`stmt`)
//!   is refused by name when the definition is first used, never silently
//!   matched as something it is not. A `vis` is the one fragment that matches
//!   nothing at all, so rustc restricts what may follow it and so does this
//!   module: `($v:vis = 1)` is refused, as rustc refuses it, rather than matched
//!   with an empty visibility.
//! - **Repetition**: `$( … )*`, `$( … )+` and `$( … )?`, with an optional
//!   separator token and nested to any depth. A trailing separator is rejected
//!   exactly as rustc rejects it; the idiom for allowing one is `$(,)?` after the
//!   repetition, which is a repetition of its own.
//! - **Fragments are parsed, not scanned.** `expr`, `ty`, `pat` and `path` are
//!   matched by asking `syn` to parse the candidate token range, longest first,
//!   so `$x:expr` before a `,` binds `a + b` and not `a`. rustc matches with an
//!   opaque parser and no backtracking; this module backtracks, which accepts
//!   some ambiguous matchers rustc rejects and never rejects one it accepts.
//! - **Hygiene**: a rename rather than a syntax context. The names a transcriber
//!   *binds* (a `let` binding, a `fn` parameter, a closure parameter, a loop
//!   label) are made unique per expansion, so
//!   they cannot be shadowed by — or shadow — a name at the call site, which is
//!   what rustc's mixed-site hygiene gives those same names. A label is renamed
//!   together with every `break`/`continue` in the same transcriber that names
//!   it, so a loop a transcriber wraps around a caller's tokens is one the caller
//!   cannot break out of by name. Field, method and
//!   path names are not renamed (they are not bindings). A `match` arm's pattern
//!   binding is renamed with the guard and body of its own arm, so the caller's
//!   tokens in the scrutinee keep their scope. `compiler/corpus/README.md` says
//!   which shapes this covers.
//! - **`$crate`** is the defining crate's root: the `crate` keyword for a
//!   definition of this crate, and the defining crate's name for one whose arms
//!   were re-read out of another crate's metadata.

use std::collections::BTreeMap;

use busty_span::Span;
use proc_macro2::{Delimiter, Group, Spacing, TokenStream, TokenTree};

/// The deepest chain of expansions this build will follow. rustc's
/// `recursion_limit` defaults to 128 and its diagnostic names the macro that
/// reached it; this bound exists for the same reason — a macro that expands to
/// itself is a stack overflow otherwise — and the diagnostic names the macro too.
pub const RECURSION_LIMIT: usize = 128;

/// What one metavariable is bound to.
#[derive(Clone, Debug)]
pub enum Binding {
    /// The tokens one fragment matched.
    Tokens(Vec<TokenTree>),
    /// One binding per iteration of the repetition that binds this name, in
    /// iteration order. The values are this name's bindings, not whole maps: a
    /// repetition over n tokens then costs O(n) bindings rather than n maps of
    /// every metavariable, which is the difference between a doubling macro being
    /// refused and a doubling macro exhausting the machine.
    Seq(Vec<Binding>),
}

pub type Bindings = BTreeMap<String, Binding>;

/// The fragment specifiers this module implements.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fragment {
    Expr,
    Ty,
    Ident,
    Pat,
    Literal,
    Tt,
    Path,
    Lifetime,
    /// A whole item: a `fn`, `mod`, `use`, a `macro_rules!` with its outer
    /// attributes, and so on. `anyhow`'s `__ensure!` takes one and hands it
    /// back unchanged, which is how a macro definition carries its own
    /// attributes (`#[macro_export]`, `#[cfg]`) through another macro.
    Item,
    /// One attribute's contents: `cfg(…)`, `doc = "…"`, `inline`. `serde`'s
    /// `forwarded_impl!` takes `$(#[$attr:meta])*` and writes the attributes back.
    Meta,
    /// A visibility qualifier, which may be *nothing at all*: `pub`, `pub(crate)`,
    /// `pub(self)`, `pub(super)`, `pub(in path)`, or no tokens. `syn`'s
    /// `Visibility` also reads a bare `crate` — the 2015 spelling — which rustc's
    /// fragment does not in this edition, so the check is written out here.
    Vis,
    /// One brace-delimited block and only that: `$b:block` matches a `{ … }` group,
    /// never a bare `unsafe`/`const` in front of one, which is what rustc matches.
    Block,
}

impl Fragment {
    fn named(name: &str) -> Option<Fragment> {
        Some(match name {
            "expr" => Fragment::Expr,
            "ty" => Fragment::Ty,
            "ident" => Fragment::Ident,
            "pat" => Fragment::Pat,
            "literal" => Fragment::Literal,
            "tt" => Fragment::Tt,
            "path" => Fragment::Path,
            "lifetime" => Fragment::Lifetime,
            "item" => Fragment::Item,
            "meta" => Fragment::Meta,
            "vis" => Fragment::Vis,
            "block" => Fragment::Block,
            _ => return None,
        })
    }

    /// The specifier as a matcher writes it, for a diagnostic that quotes one.
    fn named_as(self) -> &'static str {
        match self {
            Fragment::Expr => "expr",
            Fragment::Ty => "ty",
            Fragment::Ident => "ident",
            Fragment::Pat => "pat",
            Fragment::Literal => "literal",
            Fragment::Tt => "tt",
            Fragment::Path => "path",
            Fragment::Lifetime => "lifetime",
            Fragment::Item => "item",
            Fragment::Meta => "meta",
            Fragment::Vis => "vis",
            Fragment::Block => "block",
        }
    }

    /// Whether these tokens are one of this fragment, parsed the way the front
    /// end will parse them once they are transcribed.
    fn accepts(self, tokens: &[TokenTree]) -> bool {
        // A `vis` is the one fragment that matches nothing at all: `$v:vis` takes
        // the empty visibility of a private item.
        if tokens.is_empty() {
            return self == Fragment::Vis;
        }
        match self {
            // One token tree. A lifetime is lexed as `'` and its name, two tokens,
            // but rustc matches it as a single `:tt` — `impl_copy_clone!($ty:ident
            // $(<$lifetime:tt>)*)` takes `<'de>` this way. A glued punctuation
            // token such as `::` or `+=` is one token too: `quote_token!` receives
            // its `$curr:tt` as the whole run, and a matcher that split it into two
            // `:` tokens took the single-colon arm and built `: :` instead.
            Fragment::Tt => tokens.len() == 1 || is_one_lifetime(tokens) || is_one_punctuation(tokens),
            Fragment::Ident => matches!(tokens, [TokenTree::Ident(_)]),
            Fragment::Literal => match tokens {
                [TokenTree::Literal(_)] => true,
                // rustc's `literal` matches a minus sign before a literal.
                [TokenTree::Punct(minus), TokenTree::Literal(_)] => minus.as_char() == '-',
                _ => false,
            },
            Fragment::Lifetime => {
                matches!(tokens, [TokenTree::Punct(p), TokenTree::Ident(_)] if p.as_char() == '\'')
            }
            Fragment::Vis => is_visibility(tokens),
            Fragment::Block => {
                matches!(tokens, [TokenTree::Group(group)] if group.delimiter() == Delimiter::Brace)
            }
            Fragment::Expr | Fragment::Ty | Fragment::Pat | Fragment::Path | Fragment::Item | Fragment::Meta => {
                let stream: TokenStream = tokens.iter().cloned().collect();
                match self {
                    Fragment::Expr => syn::parse2::<syn::Expr>(stream).is_ok(),
                    Fragment::Ty => syn::parse2::<syn::Type>(stream).is_ok(),
                    // `pat` matches an or-pattern at the top level, as rustc's does:
                    // `m!(1 | 2)` is a match here that the front end then refuses
                    // by name when the expansion is read, not a "no rule matched".
                    Fragment::Pat => syn::parse::Parser::parse2(syn::Pat::parse_multi_with_leading_vert, stream).is_ok(),
                    Fragment::Path => syn::parse2::<syn::Path>(stream).is_ok(),
                    // An item is a whole item tree: attributes plus a `fn`, `mod`,
                    // `use` or `macro_rules!`. `syn::Item` is that parser, and it
                    // consumes outer attributes along with the item they decorate.
                    Fragment::Item => syn::parse2::<syn::Item>(stream).is_ok(),
                    Fragment::Meta => syn::parse2::<syn::Meta>(stream).is_ok(),
                    _ => unreachable!(),
                }
            }
        }
    }
}

/// Whether these tokens are one lifetime — `'` and its name, which rustc's `:tt`
/// matches as a single token tree even though the lexer writes two.
fn is_one_lifetime(tokens: &[TokenTree]) -> bool {
    matches!(tokens, [TokenTree::Punct(tick), TokenTree::Ident(_)] if tick.as_char() == '\'')
}

/// The end of the one `tt` token at `pos`. A lifetime is two tokens (`'` and
/// its name); a multi-character Rust punctuation token (`::`, `=>`, `+=`, `..=`,
/// `<<`) is one; and any other token is one. Adjacent characters that do not
/// spell a Rust punctuation token are separate, as rustc lexes them: `,*` is two
/// `tt`s even with no space between them.
fn tt_end(tokens: &[TokenTree], pos: usize) -> usize {
    if is_one_lifetime(&tokens[pos..(pos + 2).min(tokens.len())]) {
        return (pos + 2).min(tokens.len());
    }
    for width in [3usize, 2] {
        if pos + width <= tokens.len() && is_one_punctuation(&tokens[pos..pos + width]) {
            return pos + width;
        }
    }
    pos + 1
}

/// Whether these tokens are one multi-character Rust punctuation token, the
/// spelling the lexer joins into one `tt`: `::`, `=>`, `+=`, `..=`, `<<` and the
/// rest of the language's joined punctuation.
fn is_one_punctuation(tokens: &[TokenTree]) -> bool {
    if tokens.len() < 2 || tokens.len() > 3 {
        return false;
    }
    let mut text = String::new();
    for (i, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Punct(p) => {
                if i + 1 < tokens.len() && p.spacing() != Spacing::Joint {
                    return false;
                }
                text.push(p.as_char());
            }
            _ => return false,
        }
    }
    matches!(
        text.as_str(),
        "::" | "->" | "=>" | ".." | "<<" | ">>" | "&&" | "||" | "==" | "!=" | "<=" | ">="
            | "+=" | "-=" | "*=" | "/=" | "%=" | "^=" | "&=" | "|=" | "..=" | "..." | "<<=" | ">>="
    )
}

/// Whether these tokens are a visibility qualifier, **including the empty one**:
/// `pub`, `pub(crate)`, `pub(self)`, `pub(super)`, `pub(in path)`, or nothing.
///
/// rustc's fragment reads a `vis` with its item parser, so the spellings that are
/// not a visibility at all are the ones to refuse: a bare `crate` (the 2015
/// spelling, which `syn::Visibility` still reads as `pub(crate)`), `pub()`,
/// `pub(x)` and `pub(in)`.
fn is_visibility(tokens: &[TokenTree]) -> bool {
    match tokens {
        [] => true,
        [TokenTree::Ident(keyword)] => keyword == "pub",
        [TokenTree::Ident(keyword), TokenTree::Group(group)] => {
            keyword == "pub"
                && group.delimiter() == Delimiter::Parenthesis
                && is_restricted_visibility(&group.stream().into_iter().collect::<Vec<_>>())
        }
        _ => false,
    }
}

/// The inside of `pub( … )`: `crate`, `self`, `super`, or `in` and a path.
fn is_restricted_visibility(inside: &[TokenTree]) -> bool {
    match inside {
        [TokenTree::Ident(scope)] => matches!(scope.to_string().as_str(), "crate" | "self" | "super"),
        [TokenTree::Ident(in_word), path @ ..] => {
            in_word == "in" && syn::parse2::<syn::Path>(path.iter().cloned().collect()).is_ok()
        }
        _ => false,
    }
}

/// `*`, `+` or `?`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RepeatOp {
    ZeroOrMore,
    OneOrMore,
    ZeroOrOne,
}

impl RepeatOp {
    fn read(tokens: &[TokenTree]) -> Option<(RepeatOp, usize)> {
        let [TokenTree::Punct(p), rest @ ..] = tokens else { return None };
        let op = match p.as_char() {
            '*' => RepeatOp::ZeroOrMore,
            '+' => RepeatOp::OneOrMore,
            '?' => RepeatOp::ZeroOrOne,
            _ => return None,
        };
        Some((op, rest.len()))
    }
}

#[derive(Clone, Debug)]
enum Matcher {
    /// A literal token: an identifier, a literal or a punctuation mark.
    Token(TokenTree),
    /// A group written in a matcher: its delimiter has to match and so does its
    /// contents, which are a matcher in their own right (`$m:ident($x:expr)`).
    Group { delim: Delimiter, items: Vec<Matcher> },
    Fragment { name: String, kind: Fragment },
    Repeat { items: Vec<Matcher>, sep: Option<Vec<TokenTree>>, op: RepeatOp },
}

#[derive(Clone, Debug)]
enum Transcriber {
    Token(TokenTree),
    Group { delim: Delimiter, items: Vec<Transcriber> },
    Var(String),
    /// `$crate`: the root of the crate the definition was written in. A definition
    /// of this crate writes the `crate` keyword; one re-read from another crate's
    /// metadata writes that crate's name, because `$crate` in a macro expanded in
    /// a dependent still means the crate that defined it.
    CrateRoot,
    Repeat { items: Vec<Transcriber>, sep: Option<Vec<TokenTree>>, op: RepeatOp },
}

#[derive(Clone, Debug)]
struct Arm {
    matcher: Vec<Matcher>,
    transcriber: Vec<Transcriber>,
    /// The matcher as it was written, for a "no rule matches" diagnostic that
    /// can quote the arms the macro actually has.
    written: String,
}

/// Why an expansion failed. The caller turns each into a diagnostic with a code;
/// naming the macro is the caller's job because it is the caller that knows the
/// name the program wrote.
#[derive(Clone, Debug)]
pub enum Failure {
    /// A matcher or transcriber uses a construct this build does not implement.
    Unsupported(String),
    /// No arm's matcher accepts the invocation. `expected` is each arm's matcher
    /// as written, and `found` is the invocation's tokens.
    NoRule { expected: Vec<String>, found: String },
    /// A repetition transcribed a metavariable its pattern never bound.
    Unguarded(String),
    /// The transcriber binds a local whose name the invocation's own tokens also
    /// write. rustc separates the two with its macro hygiene; this build has none,
    /// so it refuses rather than compile a name the wrong one.
    Hygiene { name: String },
}

/// One `macro_rules!` definition: its name, where it was written, and its arms.
///
/// Cloning one is how an expansion is run without holding a borrow of the
/// definition list: a definition is a handful of token trees, and an invocation
/// takes one copy of it.
#[derive(Clone, Debug)]
pub struct Definition {
    pub name: String,
    pub span: Span,
    /// The arms, or the reason this build cannot read them. The reason is raised
    /// as a diagnostic on the first use rather than at the definition: a macro
    /// nothing invokes asks for no work.
    arms: Result<Vec<Arm>, String>,
    /// The crate whose `#[macro_export]` this definition came from, when it was
    /// re-read out of another crate's metadata: `$crate` in its arms is that
    /// crate's root. `None` is a definition written in this crate.
    origin: Option<String>,
}

impl Definition {
    /// Read one definition out of the token stream of a `macro_rules!` item —
    /// `macro_rules ! name { (matcher) => { transcriber}; … }`.
    pub fn read(name: &str, span: Span, tokens: TokenStream) -> Definition {
        Definition { name: name.to_owned(), span, arms: read_arms(tokens), origin: None }
    }

    /// Read one definition a dependency's metadata carried: the same arms, with
    /// `$crate` bound to the crate that wrote them.
    pub fn imported(name: &str, span: Span, tokens: TokenStream, krate: &str) -> Definition {
        Definition { name: name.to_owned(), span, arms: read_arms(tokens), origin: Some(krate.to_owned()) }
    }

    /// The same definition bound under another name: `use dep::shout as yell;`
    /// makes `yell!` the name an invocation is written with, and the arms are the
    /// ones `shout` expands with.
    pub fn renamed(mut self, name: &str) -> Definition {
        self.name = name.to_owned();
        self
    }

    /// The crate whose `$crate` this definition names, or `None` for this one.
    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    /// Expand one invocation whose tokens are already stripped of the delimiter
    /// the program wrote around them.
    /// Expand one invocation. `invocation` is this expansion's serial number in
    /// the crate: it is what makes the names a transcriber binds unique per
    /// expansion, so two expansions in one function cannot capture each other.
    pub fn expand(
        &self,
        tokens: TokenStream,
        invocation: u64,
        literals: &mut Vec<String>,
    ) -> Result<TokenStream, Failure> {
        let arms = self.arms.as_ref().map_err(|message| Failure::Unsupported(message.clone()))?;
        let found: Vec<TokenTree> = tokens.into_iter().collect();
        let mut expected = Vec::new();
        for arm in arms {
            expected.push(arm.written.clone());
            let Some(bindings) = match_sequence(&arm.matcher, &found) else { continue };
            // A repetition is transcribed once per iteration from one template, so
            // a name its body binds would have to be fresh in each of them; refused
            // rather than bound once and reused across the iterations.
            if let Some(name) = binding_in_repetition(&arm.transcriber, false) {
                return Err(Failure::Unsupported(format!(
                    "a repetition whose transcriber binds `{name}` with `let` is not implemented in this build, \
                     because every iteration would need its own binding of that name"
                )));
            }
            // Every string literal the *transcriber* wrote, which is what tells a
            // format string this expansion wrote from one a call site passed in
            // through a fragment: a substituted literal keeps call-site hygiene in
            // rustc, and this build has to tell the two apart to resolve an inline
            // format argument the way rustc does.
            transcriber_literals(&arm.transcriber, literals);
            let mut kinds = std::collections::HashMap::new();
            fragment_kinds(&arm.matcher, &mut kinds);
            let mut renamed = Renamer::new(invocation, kinds.clone());
            let mut scope = Vec::new();
            let transcriber = renamed.rewrite(&arm.transcriber, &mut scope, false);
            if let Some(message) = renamed.refused {
                return Err(Failure::Unsupported(message));
            }
            let mut out = Vec::new();
            transcribe(&transcriber, &bindings, &kinds, self.origin.as_deref(), &mut out)?;
            return Ok(out.into_iter().collect());
        }
        Err(Failure::NoRule { expected, found: found.iter().map(|t| t.to_string()).collect::<Vec<_>>().join(" ") })
    }
}

fn read_arms(tokens: TokenStream) -> Result<Vec<Arm>, String> {
    let items: Vec<TokenTree> = tokens.into_iter().collect();
    let mut arms = Vec::new();
    let mut at = 0usize;
    while at < items.len() {
        let TokenTree::Group(matcher) = &items[at] else {
            return Err(format!("an arm's matcher is not a delimited group (`{}`)", items[at]));
        };
        if !matches!(matcher.delimiter(), Delimiter::Parenthesis | Delimiter::Bracket) {
            return Err("an arm's matcher is written with `{ … }`; this build reads `( … )` and `[ … ]` matchers".to_owned());
        }
        at += 1;
        match (&items.get(at), &items.get(at + 1)) {
            (Some(TokenTree::Punct(eq)), Some(TokenTree::Punct(gt)))
                if eq.as_char() == '=' && eq.spacing() == Spacing::Joint && gt.as_char() == '>' => {}
            _ => return Err("an arm's matcher is not followed by `=>`".to_owned()),
        }
        at += 2;
        let Some(TokenTree::Group(transcriber)) = &items.get(at) else {
            return Err("an arm's transcriber is not a delimited group".to_owned());
        };
        at += 1;
        if let Some(TokenTree::Punct(semi)) = items.get(at) {
            if semi.as_char() == ';' {
                at += 1;
            }
        }
        let written = format!("${{{}}}", matcher.to_string());
        let matcher = matcher_sequence(matcher.stream())?;
        check_vis_follow(&matcher)?;
        arms.push(Arm {
            matcher,
            transcriber: transcriber_sequence(transcriber.stream())?,
            written,
        });
    }
    Ok(arms)
}

/// Read one matcher: literal tokens, `$name:kind` fragments and `$( … )…`
/// repetitions, in order.
fn matcher_sequence(stream: TokenStream) -> Result<Vec<Matcher>, String> {
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let mut items = Vec::new();
    let mut at = 0usize;
    while at < tokens.len() {
        match &tokens[at] {
            TokenTree::Punct(dollar) if dollar.as_char() == '$' => {
                // A `$` with nothing after it in the matcher is the **`$` token
                // itself**, not an unfinished metavariable: rustc's matcher reads a
                // lone `$` as a literal, and `syn`'s `Token!` writes `[$] => {
                // $crate::token::Dollar }` among its arms. Refusing the definition
                // for that one arm refused all 158 of the crate's `Token![…]` field
                // types with it.
                let Some(next) = tokens.get(at + 1) else {
                    items.push(Matcher::Token(TokenTree::Punct(dollar.clone())));
                    at += 1;
                    continue;
                };
                match next {
                    TokenTree::Ident(name) => {
                        let Some(TokenTree::Punct(colon)) = tokens.get(at + 2) else {
                            return Err(format!(
                                "the metavariable `${name}` in a matcher has no `:kind` after it"
                            ));
                        };
                        if colon.as_char() != ':' {
                            return Err(format!(
                                "the metavariable `${name}` in a matcher has no `:kind` after it"
                            ));
                        }
                        let Some(TokenTree::Ident(kind)) = tokens.get(at + 3) else {
                            return Err(format!("the metavariable `${name}:` has no fragment specifier"));
                        };
                        let kind = Fragment::named(&kind.to_string()).ok_or_else(|| {
                            format!(
                                "the fragment specifier `{}` of `${name}:{}` is not implemented in this build; it reads `expr`, `ty`, `ident`, `pat`, `literal`, `tt`, `path`, `lifetime`, `item`, `meta`, `vis` and `block`",
                                kind, kind
                            )
                        })?;
                        items.push(Matcher::Fragment { name: name.to_string(), kind });
                        at += 4;
                    }
                    TokenTree::Group(group) if is_repeat_delimiter(group.delimiter()) => {
                        let inner = matcher_sequence(group.stream())?;
                        let (op, sep, used) = repetition_suffix(&tokens[at + 2..])?;
                        if inner.is_empty() {
                            return Err("a repetition `$( … )` with nothing inside it".to_owned());
                        }
                        items.push(Matcher::Repeat { items: inner, sep, op });
                        at += 2 + used;
                    }
                    other => return Err(format!("a `$` in a matcher is followed by `{other}`")),
                }
            }
            TokenTree::Group(group) => {
                // A group written in a matcher is matched as a group: same
                // delimiter, same contents. `$m:ident(…)` is the common form.
                items.push(Matcher::Group {
                    delim: group.delimiter(),
                    items: matcher_sequence(group.stream())?,
                });
                at += 1;
            }
            other => {
                items.push(Matcher::Token(other.clone()));
                at += 1;
            }
        }
    }
    Ok(items)
}

/// rustc's follow rule for a `vis` fragment. A visibility may match *nothing*, so
/// the token written after it is what tells the matcher where the fragment ends;
/// rustc therefore allows only a `,`, an identifier or something that can begin a
/// type there, and refuses a definition that writes anything else. `($v:vis = 1)`
/// is a definition error in rustc, not a matcher that binds an empty visibility and
/// then matches `= 1`, and this build refuses it for the same reason rather than
/// match it as something rustc never matches.
///
/// A repetition after the `vis` is judged by what follows the repetition — rustc's
/// own answer for `$v:vis $(pub)* 1` names the `1`, not the `pub` — and a `vis`
/// that ends its sequence (or its group) is followed by nothing and is fine.
fn check_vis_follow(items: &[Matcher]) -> Result<(), String> {
    for (at, item) in items.iter().enumerate() {
        match item {
            Matcher::Fragment { name, kind: Fragment::Vis } => {
                let mut after = at + 1;
                while let Some(Matcher::Repeat { .. }) = items.get(after) {
                    after += 1;
                }
                let Some(next) = items.get(after) else { continue };
                if !can_follow_vis(next) {
                    return Err(format!(
                        "the fragment specifier `vis` of `${name}:vis` is followed by {}, which is not allowed for `vis` fragments; \
                         allowed there are: `,`, an ident or a type",
                        written_matcher(next)
                    ));
                }
            }
            Matcher::Group { items, .. } | Matcher::Repeat { items, .. } => check_vis_follow(items)?,
            Matcher::Fragment { .. } | Matcher::Token(_) => {}
        }
    }
    Ok(())
}

/// Whether the matcher element written after a `$v:vis` is one rustc allows there.
fn can_follow_vis(next: &Matcher) -> bool {
    match next {
        // A fragment is allowed when it can be a type or a name: rustc reads
        // `$v:vis $t:ty`, `$v:vis $i:ident` and `$v:vis $p:path`, and refuses
        // `$v:vis $e:expr`, `$v:vis $p:pat`, `$v:vis $l:literal` and a second
        // `$v2:vis`.
        Matcher::Fragment { kind, .. } => matches!(kind, Fragment::Ty | Fragment::Ident | Fragment::Path),
        // `(T)` and `[T]` begin a type; `{ … }` does not.
        Matcher::Group { delim, .. } => matches!(delim, Delimiter::Parenthesis | Delimiter::Bracket),
        // Any identifier, keywords included: `pub`, `crate`, `fn`, `str`, `struct`.
        Matcher::Token(TokenTree::Ident(_)) => true,
        // `,` and the punctuation a type begins with: `&T`, `*const T`,
        // `<T as A>::B`, `!`, `?Sized`, `::T`, and a lifetime (`'a` is `'` and its
        // name). A lone `:` is not `::` and is refused, as are `=`, `+`, `;`, `|`,
        // `#`, `-` and `..`.
        Matcher::Token(TokenTree::Punct(p)) => match p.as_char() {
            ',' | '&' | '*' | '<' | '!' | '?' | '\'' => true,
            ':' => p.spacing() == Spacing::Joint,
            _ => false,
        },
        Matcher::Token(TokenTree::Literal(_)) | Matcher::Token(TokenTree::Group(_)) => false,
        // A repetition is skipped over before this is asked: what a `vis` in front
        // of one is followed by is the token after the repetition.
        Matcher::Repeat { .. } => true,
    }
}

/// A matcher element as a diagnostic quotes it.
fn written_matcher(item: &Matcher) -> String {
    match item {
        Matcher::Token(token) => format!("`{token}`"),
        Matcher::Fragment { name, kind } => format!("`${name}:{}`", kind.named_as()),
        Matcher::Group { .. } => "a delimited group".to_owned(),
        Matcher::Repeat { .. } => "a repetition".to_owned(),
    }
}

fn transcriber_sequence(stream: TokenStream) -> Result<Vec<Transcriber>, String> {
    transcriber_seq(stream, false)
}

/// Read one transcriber's tokens. `literal` is set while reading the arms of a
/// `macro_rules!` written *inside* a transcriber: their `$name` metavariables
/// belong to the inner macro, not to this one, so each `$` is left as a token for
/// the inner definition's own read to bind.
fn transcriber_seq(stream: TokenStream, literal: bool) -> Result<Vec<Transcriber>, String> {
    let tokens: Vec<TokenTree> = stream.into_iter().collect();
    let mut items = Vec::new();
    let mut at = 0usize;
    while at < tokens.len() {
        // A nested `macro_rules!` definition carries its own metavariables: read the
        // whole definition literally so its arms survive to be read back as the
        // inner macro. `serde`'s `crate_root!` writes a `tri!` this way.
        if !literal {
            if let Some((nested, next)) = nested_macro_definition(&tokens, at)? {
                items.extend(nested);
                at = next;
                continue;
            }
        }
        match &tokens[at] {
            TokenTree::Punct(dollar) if dollar.as_char() == '$' && !literal => {
                let Some(next) = tokens.get(at + 1) else {
                    return Err("a transcriber ends with a `$`".to_owned());
                };
                match next {
                    // `$crate` is the defining crate's own root, which the
                    // expansion resolves: the `crate` keyword for a definition of
                    // this crate, the defining crate's name for one re-read from
                    // another crate's metadata.
                    TokenTree::Ident(name) if name == "crate" => {
                        items.push(Transcriber::CrateRoot);
                        at += 2;
                    }
                    TokenTree::Ident(name) => {
                        items.push(Transcriber::Var(name.to_string()));
                        at += 2;
                    }
                    TokenTree::Group(group) if is_repeat_delimiter(group.delimiter()) => {
                        let inner = transcriber_seq(group.stream(), false)?;
                        let (op, sep, used) = repetition_suffix(&tokens[at + 2..])?;
                        items.push(Transcriber::Repeat { items: inner, sep, op });
                        at += 2 + used;
                    }
                    other => return Err(format!("a `$` in a transcriber is followed by `{other}`")),
                }
            }
            TokenTree::Group(group) => {
                items.push(Transcriber::Group { delim: group.delimiter(), items: transcriber_seq(group.stream(), literal)? });
                at += 1;
            }
            other => {
                items.push(Transcriber::Token(other.clone()));
                at += 1;
            }
        }
    }
    Ok(items)
}

/// Read a `macro_rules!` definition written inside a transcriber, when the tokens at
/// `at` begin one: `macro_rules ! name { arms }`. Every token is kept literally —
/// each `$` included — up to and through the arms group, but the arms group itself
/// is read in literal mode so the inner macro's own repetitions survive too.
/// Returns the tokens to emit and where to resume, or `None` when `at` does not
/// begin a definition.
fn nested_macro_definition(tokens: &[TokenTree], at: usize) -> Result<Option<(Vec<Transcriber>, usize)>, String> {
    let TokenTree::Ident(word) = &tokens[at] else { return Ok(None) };
    if word != "macro_rules" {
        return Ok(None);
    }
    // `macro_rules` as a path segment is not a definition: a definition writes `!`.
    let Some(TokenTree::Punct(bang)) = tokens.get(at + 1) else { return Ok(None) };
    if bang.as_char() != '!' {
        return Ok(None);
    }
    // The arms are the first brace group after the name; the definition has no other
    // brace before it.
    let Some(arms_at) = tokens[at + 1..]
        .iter()
        .position(|token| matches!(token, TokenTree::Group(group) if group.delimiter() == Delimiter::Brace))
        .map(|offset| at + 1 + offset)
    else {
        return Ok(None);
    };
    let mut emitted: Vec<Transcriber> = Vec::new();
    let mut cursor = at;
    while cursor < arms_at {
        // A name that is this macro's own metavariable (`macro_rules! $name`)
        // substitutes the caller's ident; only the arms belong to the inner
        // definition.
        if cursor >= at + 2
            && let TokenTree::Punct(dollar) = &tokens[cursor]
            && dollar.as_char() == '$'
            && let Some(TokenTree::Ident(name)) = tokens.get(cursor + 1)
        {
            emitted.push(Transcriber::Var(name.to_string()));
            cursor += 2;
            continue;
        }
        emitted.push(Transcriber::Token(tokens[cursor].clone()));
        cursor += 1;
    }
    let TokenTree::Group(arms) = &tokens[arms_at] else { unreachable!("position found a brace group") };
    emitted.push(Transcriber::Group { delim: Delimiter::Brace, items: transcriber_seq(arms.stream(), true)? });
    Ok(Some((emitted, arms_at + 1)))
}

/// The `sep?` and the `*`/`+`/`?` after a repetition's group. Returns the
/// operator, the separator, and how many tokens were consumed.
fn repetition_suffix(tokens: &[TokenTree]) -> Result<(RepeatOp, Option<Vec<TokenTree>>, usize), String> {
    // No separator: the operator comes first.
    if let Some((op, _rest)) = RepeatOp::read(tokens) {
        return Ok((op, None, 1));
    }
    let Some(first) = tokens.first() else {
        return Err(format!("a repetition `$( … )` is not followed by `*`, `+` or `?` (tokens: {})", tokens.len()));
    };
    // A separator is one logical token: `,` is one, and `::` / `=>` are written as
    // two joined punctuation marks with the operator after them. A comma joined to
    // the operator (`,*`) is still one separator, because the next mark is the
    // operator itself.
    let width = if matches!(first, TokenTree::Punct(p) if p.spacing() == Spacing::Joint)
        && matches!(tokens.get(1), Some(TokenTree::Punct(_)))
        && RepeatOp::read(&tokens[1..]).is_none()
    {
        2
    } else {
        1
    };
    match RepeatOp::read(&tokens[width..]) {
        Some((op, _rest)) => {
            let mut sep: Vec<TokenTree> = tokens[..width].to_vec();
            // The separator's last mark is emitted alone: a joint punctuation
            // followed by no punctuation is not a token a parser reads back the same
            // way, so `,*` and `::+` both end their separator on an Alone mark.
            if let Some(last) = sep.last_mut() {
                *last = alone(last);
            }
            Ok((op, Some(sep), width + 1))
        }
        None => Err("a repetition `$( … )` is followed by a separator and not by `*`, `+` or `?`".to_owned()),
    }
}

fn alone(token: &TokenTree) -> TokenTree {
    match token {
        TokenTree::Punct(p) => TokenTree::Punct(proc_macro2::Punct::new(p.as_char(), Spacing::Alone)),
        other => other.clone(),
    }
}

fn is_repeat_delimiter(delimiter: Delimiter) -> bool {
    matches!(delimiter, Delimiter::Parenthesis | Delimiter::Bracket | Delimiter::Brace)
}

/// Match a matcher sequence against tokens, first arm first, and return what its
/// metavariables bound.
fn match_sequence(items: &[Matcher], tokens: &[TokenTree]) -> Option<Bindings> {
    let (bindings, end) = match_from(items, tokens, 0, &Bindings::new(), &Follow::End)?;
    (end == tokens.len()).then_some(bindings)
}

/// What may follow the sequence being matched.
#[derive(Clone)]
enum Follow<'a> {
    /// Nothing: the sequence has to take the rest of the input.
    End,
    /// One of these tokens, and only one of these.
    Tokens(Vec<&'a TokenTree>),
    /// Anything: the element of a repetition that has no separator, where the next
    /// element (or whatever follows the repetition) can begin at any boundary.
    Any,
}

/// Where a fragment may end, given what has to match after it: only a position
/// where the token that follows *can* be the one the rest of the matcher wants is
/// worth asking `syn` about. Without this a repetition of `expr` fragments asks
/// for every shorter range at every element — cubic in the element count,
/// measured at 192 s for 2,000 arguments.
fn candidate_ends(rest: &[Matcher], tokens: &[TokenTree], pos: usize, follow: Follow<'_>) -> Vec<usize> {
    let mut ends = Vec::new();
    match rest.first() {
        Some(Matcher::Token(wanted)) => {
            for end in pos + 1..=tokens.len() {
                if end == tokens.len() || token_matches(wanted, &tokens[end]) {
                    ends.push(end);
                }
            }
        }
        Some(_) => {
            // A fragment, a group or a repetition after this fragment: any
            // boundary could be where it starts, so every length is a candidate.
            ends.extend((pos + 1..=tokens.len()).rev());
        }
        None => match follow {
            Follow::Tokens(wanted) => {
                for end in pos + 1..=tokens.len() {
                    if end == tokens.len() || wanted.iter().any(|token| token_matches(token, &tokens[end])) {
                        ends.push(end);
                    }
                }
            }
            Follow::End => ends.push(tokens.len()),
            Follow::Any => ends.extend((pos + 1..=tokens.len()).rev()),
        },
    }
    ends
}

/// Match `items` against `tokens[pos..]`, returning the bindings and where the
/// match ended. Backtracking is over fragment lengths and over how many
/// iterations a repetition took: a fragment takes the longest range that parses
/// and still leaves the rest of the matcher with a match, and a repetition takes
/// the most iterations that do.
fn match_from(
    items: &[Matcher],
    tokens: &[TokenTree],
    pos: usize,
    bindings: &Bindings,
    follow: &Follow<'_>,
) -> Option<(Bindings, usize)> {
    let Some((head, rest)) = items.split_first() else { return Some((bindings.clone(), pos)) };
    match head {
        Matcher::Token(pattern) => {
            let found = tokens.get(pos)?;
            token_matches(pattern, found).then(|| ())?;
            match_from(rest, tokens, pos + 1, bindings, follow)
        }
        Matcher::Group { delim, items } => {
            let Some(TokenTree::Group(found)) = tokens.get(pos) else { return None };
            if found.delimiter() != *delim {
                return None;
            }
            let inside: Vec<TokenTree> = found.stream().into_iter().collect();
            let (bound, end) = match_from(items, &inside, 0, bindings, &Follow::End)?;
            (end == inside.len()).then(|| ())?;
            match_from(rest, tokens, pos + 1, &bound, follow)
        }
        Matcher::Fragment { name, kind } => {
            // A `tt` or `ident` is one token tree, a `lifetime` is two (`'` and
            // its name) and a `literal` is one or two, so their candidate lengths
            // are known. A parsed fragment
            // takes any range, but only a range that ends where the rest of the
            // matcher can pick up is worth asking `syn` about: without that filter
            // a repetition of `expr` fragments is cubic in its element count.
            let ends: Vec<usize> = match kind {
                // A `tt` is one token tree, and a lifetime `'a` is one even though it
                // is written two, so both lengths are tried when one starts here.
                Fragment::Tt if is_one_lifetime(&tokens[pos..(pos + 2).min(tokens.len())]) => vec![pos + 2, pos + 1],
                Fragment::Tt => vec![tt_end(tokens, pos)],
                Fragment::Ident => vec![pos + 1],
                Fragment::Lifetime => vec![pos + 2],
                Fragment::Literal => vec![pos + 2, pos + 1],
                // One brace group, and only one: a `{}` group is where a `block`
                // begins and ends, so there is no other length to try.
                Fragment::Block => vec![pos + 1],
                // A visibility is matched the way rustc parses it: once, longest
                // first, and none of it is given back. `pub(crate)` is one `vis`, so
                // a matcher that expects the `(crate)` to be a ty after a `pub` gets
                // nothing — that is an invocation rustc refuses and this build must
                // refuse with it. A sequence whose next token begins no visibility
                // gets the empty one, and only when there is a token there at all:
                // rustc answers an empty invocation with "unexpected end of macro
                // invocation".
                Fragment::Vis => {
                    let mut ends = Vec::new();
                    for end in [pos + 2, pos + 1] {
                        if end <= tokens.len() && is_visibility(&tokens[pos..end]) {
                            ends.push(end);
                            break;
                        }
                    }
                    if ends.is_empty() && pos < tokens.len() {
                        let starts_a_visibility =
                            matches!(tokens.get(pos), Some(TokenTree::Ident(word)) if word == "pub");
                        if !starts_a_visibility {
                            ends.push(pos);
                        }
                    }
                    ends
                }
                _ => candidate_ends(rest, tokens, pos, follow.clone()),
            };
            for end in ends {
                // Every fragment but a `vis` takes at least one token tree.
                if end > tokens.len() || end < pos || (end == pos && *kind != Fragment::Vis) {
                    continue;
                }
                if !kind.accepts(&tokens[pos..end]) {
                    continue;
                }
                let mut bound = bindings.clone();
                bound.insert(name.clone(), Binding::Tokens(tokens[pos..end].to_vec()));
                if let Some(found) = match_from(rest, tokens, end, &bound, follow) {
                    return Some(found);
                }
            }
            None
        }
        Matcher::Repeat { items: inner, sep, op } => {
            let least = if *op == RepeatOp::OneOrMore { 1 } else { 0 };
            // The repetition's iterations, in order, and where each one ends. A
            // separator is only consumed when another iteration follows it: rustc
            // rejects a trailing separator for `$( … ),*` ("unexpected end of macro
            // invocation"), and a macro that wants one writes `$( … ),* $(,)?`.
            // Nothing is cloned per iteration: a repetition over n tokens would
            // otherwise hold O(n²) bindings before the first candidate is tried.
            let names = metavariables(inner);
            let mut iterations: BTreeMap<String, Vec<Binding>> = names.iter().map(|name| (name.clone(), Vec::new())).collect();
            let mut ends: Vec<usize> = vec![pos];
            let mut at = pos;
            loop {
                // Inside a repetition the last element is followed by the
                // repetition's separator *or* by whatever follows the repetition
                // itself (`$( $e:expr ),* ;` ends an element at `;`), and with
                // neither it may end anywhere: `$( $e:expr )*` over `1 2 3` is
                // three elements, and only asking `syn` about every boundary finds
                // them.
                // What an element can be followed by: the repetition's separator,
                // the tokens the rest of *this* matcher starts with, and whatever
                // follows the whole sequence. A `$( $e:expr ),* ;` ends an element
                // at the `;` as well as at a `,`.
                let element_follow = element_followers(sep, rest, follow);
                let Some((bound, end)) = match_from(inner, tokens, at, &Bindings::new(), &element_follow) else { break };
                if end == at {
                    break;
                }
                for (name, taken) in iterations.iter_mut() {
                    let element = bound.get(name).cloned().unwrap_or(Binding::Tokens(Vec::new()));
                    taken.push(element);
                }
                at = end;
                ends.push(at);
                match sep {
                    Some(written) => {
                        let mut matched = true;
                        for (offset, pattern) in written.iter().enumerate() {
                            match tokens.get(at + offset) {
                                Some(found) if token_matches(pattern, found) => {}
                                _ => {
                                    matched = false;
                                    break;
                                }
                            }
                        }
                        if matched {
                            at += written.len();
                        } else {
                            break;
                        }
                    }
                    None => {}
                }
            }
            // Longest first: the greedy repetition is the one a matcher means, and
            // the shorter prefixes are only tried when the rest fails.
            let total = ends.len() - 1;
            for count in (least..=total).rev() {
                let mut bound = bindings.clone();
                for (name, taken) in &iterations {
                    bound.insert(name.clone(), Binding::Seq(taken[..count].to_vec()));
                }
                if let Some(found) = match_from(rest, tokens, ends[count], &bound, follow) {
                    return Some(found);
                }
            }
            None
        }
    }
}

/// The names bound by the pattern of each `match` arm in one transcriber brace
/// group: what is before a `=>`, and for every arm after the first, what follows
/// the last top-level `,` (the arm body is the part before it).
fn arm_patterns(items: &[Transcriber], names: &mut Vec<String>) {
    let mut segment: Vec<Transcriber> = Vec::new();
    let mut arrows = 0usize;
    let mut at = 0usize;
    while at < items.len() {
        let arrow = matches!(
            (items.get(at), items.get(at + 1)),
            (Some(Transcriber::Token(TokenTree::Punct(eq))), Some(Transcriber::Token(TokenTree::Punct(gt))))
                if eq.as_char() == '=' && gt.as_char() == '>'
        );
        if arrow {
            let pattern = match arrows {
                0 => &segment[..],
                _ => match segment.iter().rposition(|item| matches!(item, Transcriber::Token(TokenTree::Punct(p)) if p.as_char() == ',')) {
                    Some(comma) => &segment[comma + 1..],
                    None => &segment[..],
                },
            };
            pattern_names(pattern, names);
            arrows += 1;
            segment.clear();
            at += 2;
            continue;
        }
        segment.push(items[at].clone());
        at += 1;
    }
}

/// Every name a pattern binds: an identifier that no path, variant or type
/// position claims, inside groups as well as at the top level.
fn pattern_names(items: &[Transcriber], names: &mut Vec<String>) {
    let mut at = 0usize;
    while at < items.len() {
        match &items[at] {
            Transcriber::Token(TokenTree::Ident(name)) => {
                if binds_a_name(name, items, at) {
                    names.push(name.to_string());
                }
                at += 1;
            }
            Transcriber::Group { items: inside, .. } | Transcriber::Repeat { items: inside, .. } => {
                pattern_names(inside, names);
                at += 1;
            }
            _ => at += 1,
        }
    }
}

/// Whether the identifier at `at` is in a binding position.
fn binds_a_name(name: &proc_macro2::Ident, items: &[Transcriber], at: usize) -> bool {
    let word = name.to_string();
    if matches!(
        word.as_str(),
        "mut" | "self" | "crate" | "super" | "ref" | "true" | "false" | "let" | "match" | "if" | "else" | "fn" | "return" | "in" | "as"
            | "const" | "static" | "move" | "while" | "loop"
    ) || word.starts_with('_')
    {
        return false;
    }
    // A path segment: `::name`, `name::`, `name(…)` or `name{…}` (a variant), and
    // a field after a dot.
    if let Some(Transcriber::Token(TokenTree::Punct(previous))) = at.checked_sub(1).and_then(|index| items.get(index)) {
        if previous.as_char() == ':' || previous.as_char() == '.' {
            return false;
        }
    }
    match items.get(at + 1) {
        Some(Transcriber::Token(TokenTree::Punct(next))) if next.as_char() == ':' || next.as_char() == '<' || next.as_char() == '.' => false,
        Some(Transcriber::Group { .. }) => false,
        _ => true,
    }
}

/// Every string literal written in a transcriber, as the value a format string
/// would have: `lit.to_string()` is the token's source text, so it is parsed back
/// through `syn` for the one place escaping matters.
fn transcriber_literals(items: &[Transcriber], out: &mut Vec<String>) {
    for item in items {
        match item {
            Transcriber::Group { items: inside, .. } => transcriber_literals(inside, out),
            Transcriber::Token(TokenTree::Literal(literal)) => {
                let text = literal.to_string();
                if !text.starts_with('"') {
                    continue;
                }
                if let Ok(value) = syn::parse_str::<syn::LitStr>(&text) {
                    out.push(value.value());
                }
            }
            // A `$x` metavariable and a repetition's body are not literals the
            // transcriber wrote: what a repetition repeats is its template, so its
            // arm is walked like any other.
            Transcriber::Repeat { items, .. } => transcriber_literals(items, out),
            Transcriber::Token(_) | Transcriber::Var(_) | Transcriber::CrateRoot => {}
        }
    }
}

/// Every metavariable a matcher sequence binds, repetitions included.
fn metavariables(items: &[Matcher]) -> Vec<String> {
    let mut names = Vec::new();
    collect_matcher_vars(items, &mut names);
    names
}

fn collect_matcher_vars(items: &[Matcher], names: &mut Vec<String>) {
    for item in items {
        match item {
            Matcher::Fragment { name, .. } => names.push(name.clone()),
            Matcher::Group { items, .. } | Matcher::Repeat { items, .. } => collect_matcher_vars(items, names),
            Matcher::Token(_) => {}
        }
    }
}

/// What each metavariable of one arm was matched as, by name.
fn fragment_kinds(matcher: &[Matcher], out: &mut std::collections::HashMap<String, Fragment>) {
    for item in matcher {
        match item {
            Matcher::Fragment { name, kind } => {
                out.insert(name.clone(), *kind);
            }
            Matcher::Group { items, .. } | Matcher::Repeat { items, .. } => fragment_kinds(items, out),
            Matcher::Token(_) => {}
        }
    }
}

/// Whether an operator stands beside the item at `at`, which is where a
/// parenthesis around a substituted fragment changes nothing and rustc's invisible
/// delimiter changes the tree.
fn operator_neighbour(items: &[Transcriber], at: usize) -> bool {
    let operator = |item: Option<&Transcriber>| match item {
        Some(Transcriber::Token(TokenTree::Punct(p))) => {
            matches!(p.as_char(), '+' | '-' | '*' | '/' | '%' | '^' | '&' | '|' | '<' | '>' | '!')
                // The first half of `==` or `!=`: a lone `=` is an assignment
                // target, which is a place and must stay ungrouped.
                || (p.as_char() == '=' && p.spacing() == proc_macro2::Spacing::Joint)
        }
        Some(Transcriber::Token(TokenTree::Ident(word))) => word == "as",
        _ => false,
    };
    operator(at.checked_sub(1).and_then(|back| items.get(back))) || operator(items.get(at + 1))
}

/// Whether an item parsed from these tokens carries a `fn` body anywhere inside
/// it: a free `fn`, a method in an `impl`, a method with a default body in a
/// `trait`, or any of those nested in a `mod { … }`.
///
/// [`strip_fn_bodies`](crate::strip_fn_bodies) blanks every function body in the
/// source before a macro's arguments are tokenised, so a `fn` reached through an
/// `:item` fragment holds an empty body here. The caller refuses it rather than
/// expand a function whose body was silently dropped.
fn item_carries_fn_body(tokens: &[TokenTree]) -> bool {
    fn has_body(item: &syn::Item) -> bool {
        match item {
            // A free `fn` only parses as `Item::Fn` with a body present; the body
            // is the stripped (empty) block, but its existence is what matters.
            syn::Item::Fn(_) => true,
            syn::Item::Impl(found) => found.items.iter().any(|i| matches!(i, syn::ImplItem::Fn(_))),
            // A trait method declaration (`fn m();`) has no default body and is
            // fine to forward; only a `{ … }` default carries one.
            syn::Item::Trait(found) => found.items.iter().any(|i| matches!(i, syn::TraitItem::Fn(f) if f.default.is_some())),
            syn::Item::Mod(found) => found
                .content
                .as_ref()
                .map(|(_, items)| items.iter().any(has_body))
                .unwrap_or(false),
            _ => false,
        }
    }
    let stream: TokenStream = tokens.iter().cloned().collect();
    syn::parse2::<syn::Item>(stream).map(|item| has_body(&item)).unwrap_or(false)
}

fn transcribe(
    items: &[Transcriber],
    bindings: &Bindings,
    kinds: &std::collections::HashMap<String, Fragment>,
    origin: Option<&str>,
    out: &mut Vec<TokenTree>,
) -> Result<(), Failure> {
    for (at, item) in items.iter().enumerate() {
        match item {
            Transcriber::Token(token) => out.push(token.clone()),
            // `$crate` is the root of the crate that wrote the definition. A
            // definition of this crate writes the `crate` keyword, which every
            // later phase already understands; one re-read from another crate's
            // metadata writes `::` and that crate's name, which is the path the
            // dependent can spell to the same items. The leading `::` is what makes
            // it the crate and not a module the call site happens to declare.
            Transcriber::CrateRoot => match origin {
                None => out.push(TokenTree::Ident(proc_macro2::Ident::new("crate", proc_macro2::Span::call_site()))),
                Some(krate) => {
                    out.push(TokenTree::Punct(proc_macro2::Punct::new(':', Spacing::Joint)));
                    out.push(TokenTree::Punct(proc_macro2::Punct::new(':', Spacing::Alone)));
                    out.push(TokenTree::Ident(proc_macro2::Ident::new(krate, proc_macro2::Span::call_site())));
                }
            },
            Transcriber::Group { delim, items } => {
                let mut inner = Vec::new();
                transcribe(items, bindings, kinds, origin, &mut inner)?;
                out.push(TokenTree::Group(Group::new(*delim, inner.into_iter().collect())));
            }
            Transcriber::Var(name) => match bindings.get(name) {
                Some(Binding::Tokens(tokens)) => {
                    // This build blanks every function body before a macro sees
                    // its arguments (`strip_fn_bodies`), so a `fn` forwarded
                    // through an `:item` fragment arrives with an empty body and
                    // the expansion would silently drop the real one. Refuse the
                    // shape rather than mis-compile it: the body is not here to
                    // carry, and a `()`-returning body would compile to nothing.
                    if matches!(kinds.get(name), Some(Fragment::Item)) && item_carries_fn_body(tokens) {
                        return Err(Failure::Unsupported(
                            "a `fn` body carried through an `:item` fragment is not implemented in this build: \
                             function bodies are stripped before a macro sees its arguments, so the forwarded \
                             body would be lost. Write the function at item position instead of forwarding it"
                                .to_owned(),
                        ));
                    }
                    // rustc substitutes a parsed fragment inside invisible
                    // delimiters, so `$e * 2` with `1 + 1` is `(1 + 1) * 2`. This
                    // has no invisible delimiter to use, so it writes the
                    // parenthesis — but only where the writing *is* the same tree.
                    // A parenthesis next to an operator binds what the delimiter
                    // binds; one in a place position (`$e.m = 4`) would make the
                    // place a temporary, so the fragment is left as written there.
                    // A type, pattern or path fragment is spliced as written too:
                    // those layers do not accept a group where the delimiter sits.
                    let grouped = tokens.len() > 1
                        && matches!(kinds.get(name), Some(Fragment::Expr))
                        && operator_neighbour(items, at);
                    match grouped {
                        true => out.push(TokenTree::Group(Group::new(Delimiter::Parenthesis, tokens.iter().cloned().collect()))),
                        false => out.extend(tokens.iter().cloned()),
                    }
                }
                Some(Binding::Seq(_)) => {
                    return Err(Failure::Unguarded(name.clone()));
                }
                None => return Err(Failure::Unguarded(name.clone())),
            },
            Transcriber::Repeat { items, sep, op } => {
                let Some(count) = repetition_count(items, bindings) else {
                    return Err(Failure::Unsupported(
                        "a repetition in a transcriber binds no metavariable that a matcher repetition bound".to_owned(),
                    ));
                };
                if count == 0 && *op == RepeatOp::OneOrMore {
                    // A `+` matcher that matched zero iterations cannot happen:
                    // the matcher required one. Recorded rather than silent.
                    return Err(Failure::Unsupported("a `+` repetition transcribed zero iterations".to_owned()));
                }
                for index in 0..count {
                    // The map this iteration sees: each metavariable the
                    // repetition bound takes the value it held in this iteration,
                    // and a metavariable an outer repetition bound is carried
                    // through. Nothing else is cloned.
                    let mut one: Bindings = Bindings::new();
                    for (name, binding) in bindings {
                        let value = match binding {
                            Binding::Seq(taken) if taken.len() == count => taken[index].clone(),
                            other => other.clone(),
                        };
                        one.insert(name.clone(), value);
                    }
                    transcribe(items, &one, kinds, origin, out)?;
                    if let Some(separator) = sep {
                        if index + 1 < count {
                            out.extend(separator.iter().cloned());
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// How many iterations this transcriber repetition runs: the length of the first
/// metavariable a matcher repetition bound inside it.
fn repetition_count(items: &[Transcriber], bindings: &Bindings) -> Option<usize> {
    fn names_of(items: &[Transcriber], names: &mut Vec<String>) {
        for item in items {
            match item {
                Transcriber::Var(name) => names.push(name.clone()),
                Transcriber::Group { items, .. } => names_of(items, names),
                Transcriber::Repeat { items, .. } => names_of(items, names),
                Transcriber::Token(_) | Transcriber::CrateRoot => {}
            }
        }
    }
    let mut names = Vec::new();
    names_of(items, &mut names);
    for name in names {
        if let Some(Binding::Seq(taken)) = bindings.get(&name) {
            return Some(taken.len());
        }
    }
    None
}

/// What may follow one element of a repetition: its separator, the first token of
/// the rest of the matcher, and whatever follows the sequence — `Any` once any of
/// those is not a literal token, because then only trying every boundary is sound.
fn element_followers<'a>(sep: &'a Option<Vec<TokenTree>>, rest: &'a [Matcher], follow: &'a Follow<'a>) -> Follow<'a> {
    let mut written: Vec<&TokenTree> = Vec::new();
    // The separator's first mark is the one an element ends before; the rest of a
    // multi-mark separator (`::`) sits inside the boundary, not at it.
    if let Some(separator) = sep.as_ref().and_then(|marks| marks.first()) {
        written.push(separator);
    }
    match rest.first() {
        Some(Matcher::Token(token)) => written.push(token),
        Some(_) => return Follow::Any,
        None => {}
    }
    match follow {
        Follow::End => {}
        Follow::Tokens(also) => written.extend(also.iter().copied()),
        Follow::Any => return Follow::Any,
    }
    match sep {
        // Without a separator the next element can start anywhere, so no set of
        // follower tokens describes the boundary.
        None => Follow::Any,
        Some(_) => Follow::Tokens(written),
    }
}

/// Whether a matcher's literal token is the token found. Punctuation compares by
/// character and not by spacing: the `,` of a `$( … ),*` matcher is written joined to
/// the `*` and the `,` a program writes is not, and rustc matches the two. The
/// cost is that a matcher written as `= >` would also match `=>`, which no
/// sensible arm does.
fn token_matches(pattern: &TokenTree, found: &TokenTree) -> bool {
    match (pattern, found) {
        (TokenTree::Ident(a), TokenTree::Ident(b)) => a == b,
        (TokenTree::Literal(a), TokenTree::Literal(b)) => a.to_string() == b.to_string(),
        (TokenTree::Punct(a), TokenTree::Punct(b)) => a.as_char() == b.as_char(),
        (TokenTree::Group(a), TokenTree::Group(b)) => {
            a.delimiter() == b.delimiter() && a.stream().to_string() == b.stream().to_string()
        }
        _ => false,
    }
}

/// The names a transcriber writes are def-site names in rustc: a `let` binding or
/// a parameter it introduces is a *different* name from the caller's `x`, so the
/// two do not shadow each other. This build resolves by name, so the names a
/// transcriber binds are renamed per expansion — `x` becomes `x` plus this
/// expansion's serial number — which keeps the two apart for the resolver that
/// comes after. A name from a metavariable is never touched: those are the
/// caller's tokens and must resolve where the call was written.
struct Renamer {
    invocation: u64,
    fresh: usize,
    kinds: std::collections::HashMap<String, Fragment>,
    /// A shape this walk cannot decide, reported by the caller as a refusal rather
    /// than resolved to whichever reading happens to be cheaper.
    refused: Option<String>,
}

/// Whether the brace group at `at` opens a struct literal's field list rather
/// than a block: `Some(true)` for a field list, `Some(false)` for a block, and
/// `None` when the tokens in front of the brace do not decide it.
///
/// A brace that a block keyword or a closure's `|` governs opens a block. A brace
/// that follows a path, or that sits where an operand goes (after a lone `=`, `,`,
/// `;` or an arm's `=>`), opens a struct literal's body. A path in between — a
/// path's segments, a call's arguments, a literal — belongs to the head either way
/// and is stepped over. Two heads decide nothing: a metavariable, which stands for
/// tokens this cannot see, and an operator that is neither a lone `=` nor an
/// operand boundary.
fn opens_a_struct_literal(
    items: &[Transcriber],
    at: usize,
    kinds: &std::collections::HashMap<String, Fragment>,
) -> Option<bool> {
    let mut saw_path = false;
    let mut index = at;
    let mut steps = 0;
    while let Some(back) = index.checked_sub(1) {
        index = back;
        steps += 1;
        if steps > 256 {
            return None;
        }
        // A multi-character operator joins its halves in either direction: the
        // first half is Joint towards the second, and the second sees the first
        // behind it.
        let joined = matches!(items.get(back.wrapping_sub(1)), Some(Transcriber::Token(TokenTree::Punct(p))) if p.spacing() == proc_macro2::Spacing::Joint)
            || matches!(items.get(back), Some(Transcriber::Token(TokenTree::Punct(p))) if p.spacing() == proc_macro2::Spacing::Joint);
        match items.get(back) {
            Some(Transcriber::Token(TokenTree::Ident(word))) => {
                if matches!(
                    word.to_string().as_str(),
                    "if" | "while" | "match" | "for" | "in" | "else" | "loop" | "fn" | "unsafe" | "impl" | "trait"
                        | "const" | "static"
                ) {
                    return Some(false);
                }
                // `return P { x }` is a literal in an operand: the keyword opens an
                // operand, not a block, so the path between it and the brace decides.
                if matches!(word.to_string().as_str(), "return" | "yield" | "break" | "continue") {
                    return Some(saw_path);
                }
                saw_path = true;
            }
            Some(Transcriber::Token(TokenTree::Punct(p))) => {
                // `|x: i64| -> Pair<i64, i64> { … }`: what stands between the arrow
                // and the brace is the closure's return type, so the brace is its
                // body. A path in front of it is not a literal's type.
                if p.as_char() == '-' && matches!(items.get(back + 1), Some(Transcriber::Token(TokenTree::Punct(next))) if next.as_char() == '>') {
                    return Some(false);
                }
                let arrow = p.as_char() == '>' && joined && matches!(items.get(back.wrapping_sub(1)), Some(Transcriber::Token(TokenTree::Punct(equal))) if equal.as_char() == '=');
                if arrow {
                    return Some(saw_path);
                }
                // `kv! { … }` is a macro invocation written with braces: the body is
                // tokens for that macro, not a field list and not a block.
                if p.as_char() == '!' {
                    return Some(false);
                }
                // A `=` or a `|` that is the second half of `==`, `!=`, `<=`, `>=` or
                // `||` belongs to an operator, so the head goes on: it is the
                // operator, not an operand boundary or a closure bar.
                let operator_tail = joined && matches!(p.as_char(), '=' | '|' | '&' | '<' | '>' | '!');
                match p.as_char() {
                    '=' | '|' if operator_tail => {}
                    // `f: { n }` is a block and `f: Q { n }` is a literal, so the
                    // colon leaves the answer to the path that follows it. The
                    // colons of a `::` are not that colon: `if m::g() { x }` keeps
                    // looking for the condition's keyword.
                    ':' if p.spacing() == proc_macro2::Spacing::Joint
                        || matches!(items.get(back.wrapping_sub(1)), Some(Transcriber::Token(TokenTree::Punct(before))) if before.as_char() == ':') => {}
                    ':' => return Some(saw_path),
                    // A bar that closes a closure's parameters opens its body, where
                    // the path in front of the brace is the body's; a bar between two
                    // operands (`a | b { … }`) is arithmetic, and the brace is a block.
                    '|' => {
                        // A bar closes a closure's parameters when another bar stands
                        // somewhere before it at this level; a bar between two
                        // operands is arithmetic and the brace after it is a block.
                        let closes = items[..back]
                            .iter()
                            .any(|item| matches!(item, Transcriber::Token(TokenTree::Punct(open)) if open.as_char() == '|'));
                        return Some(closes && saw_path);
                    }
                    '=' | ',' | ';' => return Some(saw_path),
                    _ => {}
                }
            }
            // A brace that closes a statement before this one ends the search.
            Some(Transcriber::Group { delim: Delimiter::Brace, .. }) => return Some(saw_path),
            // A parameter list in front of the brace is a `fn`'s: what follows it is
            // the body, not a field list.
            Some(Transcriber::Group { delim: Delimiter::Parenthesis, .. }) => return Some(false),
            // A metavariable or a repetition stands for tokens this cannot see.
            // One that follows an operator or a condition's keyword is an operand of
            // the head, not the head — `if $a == $b { … }` — and the search goes on.
            // One standing directly in front of the brace is the head: a `path` or an
            // `expr` is a value, and a value followed by a brace is a literal's field
            // list; anything else could be a path this cannot see, so it decides
            // nothing.
            Some(Transcriber::Var(_)) | Some(Transcriber::Repeat { .. }) => {
                let before = items.get(back.wrapping_sub(1));
                let operand = match before {
                    Some(Transcriber::Token(TokenTree::Punct(p))) => {
                        matches!(p.as_char(), '=' | '!' | '<' | '>' | '&' | '|' | '+' | '-' | '*' | '/' | '%' | '^')
                    }
                    Some(Transcriber::Token(TokenTree::Ident(word))) => matches!(
                        word.to_string().as_str(),
                        "if" | "while" | "match" | "for" | "in" | "else"
                    ),
                    _ => false,
                };
                if !operand {
                    // An `ident` directly in front of the brace is a name, and a name
                    // cannot take a block — `$name { … }` is a struct literal's field
                    // list (or a struct pattern), never a block. A `path` or an `expr`
                    // is the same kind of value. `serde`'s `primitive_deserializer!`
                    // writes `$name { value, marker: PhantomData }` this way.
                    let value = matches!(items.get(back), Some(Transcriber::Var(name))
                        if matches!(kinds.get(name), Some(Fragment::Expr | Fragment::Path | Fragment::Ident)));
                    return value.then_some(true);
                }
            }
            _ => {}
        }
    }
    Some(saw_path)
}

/// The name a lone field-list element uses, when it is one this expansion bound.
/// Only a brace whose head left the question open needs this: the element could be
/// a struct-literal shorthand (which must keep its label) or a block's tail
/// expression (which must be renamed), and the tokens cannot say which.
fn ambiguous_shorthand(items: &[Transcriber], scope: &[(String, String)]) -> Option<String> {
    let mut at = 0usize;
    while at < items.len() {
        if let Transcriber::Token(TokenTree::Ident(name)) = &items[at] {
            let starts = at == 0 || matches!(items.get(at - 1), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ',');
            let ends = match items.get(at + 1) {
                None => true,
                Some(Transcriber::Token(TokenTree::Punct(p))) => p.as_char() == ',',
                _ => false,
            };
            if starts && ends && scope.iter().any(|(written, _)| written == &name.to_string()) {
                return Some(name.to_string());
            }
        }
        at += 1;
    }
    None
}

/// Whether the item at `at` is the lone `=` of a `let` statement: not the first
/// half of `=>` or `==` (Joint), and not the second character of `!=`, `<=`, `>=`
/// or `+=`, whose first character is Joint.
fn is_lone_equals(items: &[Transcriber], at: usize) -> bool {
    let Some(Transcriber::Token(TokenTree::Punct(equal))) = items.get(at) else { return false };
    if equal.as_char() != '=' || equal.spacing() != Spacing::Alone {
        return false;
    }
    !matches!(
        at.checked_sub(1).and_then(|back| items.get(back)),
        Some(Transcriber::Token(TokenTree::Punct(p))) if p.spacing() == Spacing::Joint
    )
}

/// Whether the `let` at `at` opens a pattern in a condition rather than a local
/// binding: `if let …`, `else if let …`, `while let …`, and the `&& let …` of a
/// let-chain.
fn condition_clause(items: &[Transcriber], at: usize) -> bool {
    match at.checked_sub(1).and_then(|back| items.get(back)) {
        Some(Transcriber::Token(TokenTree::Ident(keyword))) => keyword == "if" || keyword == "while",
        // `&&`: the operator that chains one clause to the next. A single `&`
        // cannot stand in front of a `let`, so requiring the pair is exact.
        Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '&' => matches!(
            at.checked_sub(2).and_then(|back| items.get(back)),
            Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '&'
        ),
        _ => false,
    }
}

/// The name a `let` inside a repetition binds, if there is one.
fn binding_in_repetition(items: &[Transcriber], in_repeat: bool) -> Option<String> {
    let mut at = 0usize;
    while at < items.len() {
        match &items[at] {
            Transcriber::Token(TokenTree::Ident(word)) if in_repeat && word == "let" => {
                let end = (at..items.len())
                    .find(|index| matches!(items.get(*index), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ';'))
                    .unwrap_or(items.len());
                let equal = (at + 1..end).find(|index| is_lone_equals(items, *index)).unwrap_or(end);
                // A destructuring pattern binds every name in it, and each of them
                // would need its own binding per iteration.
                let mut names = Vec::new();
                pattern_names(&items[at + 1..equal], &mut names);
                if let Some(name) = names.into_iter().next() {
                    return Some(name);
                }
                if let Some(Transcriber::Token(TokenTree::Ident(name))) = items.get(at + 1) {
                    // `let _ = …` discards, so nothing would be reused across the
                    // iterations and nothing needs a fresh name.
                    if name != "_" {
                        return Some(name.to_string());
                    }
                }
            }
            // A `let` inside a group is inside that group's own block scope, and each
            // iteration writes its own copy of the group, so the binding is fresh per
            // iteration already — only a `let` at the repetition's *direct* level would
            // want one name across iterations. `serde`'s `array_impls!` binds
            // `fail_idx` inside a nested `impl { fn … { … } }` this way.
            Transcriber::Group { items: inside, .. } if !in_repeat => {
                if let Some(name) = binding_in_repetition(inside, in_repeat) {
                    return Some(name);
                }
            }
            Transcriber::Repeat { items: inside, .. } => {
                if let Some(name) = binding_in_repetition(inside, true) {
                    return Some(name);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

impl Renamer {
    fn new(invocation: u64, kinds: std::collections::HashMap<String, Fragment>) -> Renamer {
        Renamer { invocation, fresh: 0, refused: None, kinds }
    }

    fn name(&mut self, written: &proc_macro2::Ident) -> proc_macro2::Ident {
        self.fresh += 1;
        let fresh = format!("{written}__macro{}_{}", self.invocation, self.fresh);
        proc_macro2::Ident::new(&fresh, written.span())
    }

    /// Rename every name a `let` pattern binds, and nothing else.
    ///
    /// This runs on tokens, before the metavariables are substituted, so a name a
    /// `$( … )` bound is the caller's and keeps its spelling while a name the
    /// transcriber writes itself gets a fresh one. `field_position` says the next
    /// identifier stands where a struct pattern's field name goes, where it names
    /// a field instead of binding one — and an identifier that is both (`P { x }`)
    /// is spelled out as `x: x__macro…` so the field keeps its name and the
    /// binding takes the fresh one.
    fn rename_bindings(
        &mut self,
        items: &[Transcriber],
        field_list: bool,
        match_pattern: bool,
        out: &mut Vec<Transcriber>,
        binds: &mut Vec<(String, String)>,
    ) {
        let mut at = 0usize;
        let mut field_position = field_list;
        while at < items.len() {
            match &items[at] {
                Transcriber::Token(TokenTree::Ident(word)) => {
                    let written = word.to_string();
                    if matches!(
                        written.as_str(),
                        "mut" | "ref" | "_" | "self" | "true" | "false" | "crate" | "super" | "Self"
                    ) {
                        out.push(items[at].clone());
                        at += 1;
                        continue;
                    }
                    let next = items.get(at + 1);
                    // A unit variant (`None`, `Break`) is a path, not a binding:
                    // in a match pattern the capitalised spelling names the
                    // declaration, and the resolver decides it later.
                    if match_pattern && written.chars().next().is_some_and(|c| c.is_uppercase()) {
                        out.push(items[at].clone());
                        at += 1;
                        continue;
                    }
                    // `::` is a path's separator and its first colon is Joint.
                    let followed_by_path = matches!(
                        next,
                        Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':' && p.spacing() == Spacing::Joint
                    );
                    // `Some(x)` and `P { x }` name a variant or a struct: an
                    // identifier in front of a group is a path, never a binding.
                    let followed_by_group = matches!(
                        next,
                        Some(Transcriber::Group { delim: Delimiter::Parenthesis | Delimiter::Brace, .. })
                    );
                    let after_separator = matches!(
                        at.checked_sub(1).and_then(|back| items.get(back)),
                        Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':'
                    ) && matches!(
                        at.checked_sub(2).and_then(|back| items.get(back)),
                        Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':'
                    );
                    if followed_by_path || followed_by_group || after_separator {
                        out.push(items[at].clone());
                        at += 1;
                        continue;
                    }
                    let followed_by_colon = matches!(
                        next,
                        Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':' && p.spacing() == Spacing::Alone
                    );
                    if field_position && followed_by_colon {
                        // A field's name; the pattern that binds it follows.
                        out.push(items[at].clone());
                        field_position = false;
                        at += 1;
                        continue;
                    }
                    if !field_list && followed_by_colon {
                        // A type annotation follows the whole pattern: `let x: Ty =
                        // …` binds `x` and names a type after it, so the binding is
                        // renamed and the annotation is carried as written.
                        let fresh = self.name(word);
                        binds.push((written, fresh.to_string()));
                        out.push(Transcriber::Token(TokenTree::Ident(fresh)));
                        out.extend(items[at + 1..].iter().cloned());
                        return;
                    }
                    let fresh = self.name(word);
                    binds.push((written, fresh.to_string()));
                    if field_position {
                        out.push(items[at].clone());
                        out.push(Transcriber::Token(TokenTree::Punct(proc_macro2::Punct::new(':', Spacing::Alone))));
                    }
                    out.push(Transcriber::Token(TokenTree::Ident(fresh)));
                    field_position = false;
                    at += 1;
                }
                Transcriber::Group { delim, items: inside } => {
                    let mut rewritten = Vec::with_capacity(inside.len());
                    self.rename_bindings(inside, *delim == Delimiter::Brace, match_pattern, &mut rewritten, binds);
                    out.push(Transcriber::Group { delim: *delim, items: rewritten });
                    field_position = false;
                    at += 1;
                }
                Transcriber::Token(TokenTree::Punct(punct)) if field_list && punct.as_char() == ',' => {
                    out.push(items[at].clone());
                    field_position = true;
                    at += 1;
                }
                other => {
                    out.push(other.clone());
                    at += 1;
                }
            }
        }
    }

    /// Rewrite a transcriber, renaming every name it binds and every use of one,
    /// scope by scope: a brace group is a scope, and a repetition is transparent
    /// because it splices into the scope around it.
    fn rewrite(
        &mut self,
        items: &[Transcriber],
        scope: &mut Vec<(String, String)>,
        literal_body: bool,
    ) -> Vec<Transcriber> {
        let depth = scope.len();
        let mut out = Vec::with_capacity(items.len());
        let mut at = 0usize;
        // A binding a closure or a `fn` writes is in scope for its body and no
        // further: this is where the enclosing sequence's scope comes back.
        // The mark, and whether a comma ends it (a closure's parameters do, a
        // `fn`'s do not, because a return type may carry one).
        let mut pop_at: Option<(usize, bool)> = None;
        while at < items.len() {
            match &items[at] {
                Transcriber::Token(TokenTree::Ident(word)) if word == "let" && condition_clause(items, at) => {
                    // The `let` of an `if let`, a `while let` or a let-chain is not
                    // a statement: its pattern binds inside the then-block and
                    // nowhere else, so renaming it the way a statement's binding is
                    // renamed would rename the pattern and leave every use of it in
                    // the block as written, which is an unresolved name. A `match`
                    // arm's bindings written here are left as written for the same
                    // reason, and the clause is left whole.
                    out.push(items[at].clone());
                    at += 1;
                }
                Transcriber::Token(TokenTree::Ident(word)) if word == "let" => {
                    // `let x = x + 1` names a *new* `x`: the initialiser reads the
                    // binding that was in scope before this statement, so the
                    // statement is rewritten as a whole and its binding pushed only
                    // once the initialiser is behind it.
                    let end = (at..items.len())
                        .find(|index| matches!(items.get(*index), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ';'))
                        .unwrap_or(items.len());
                    // The binding is whatever sits between `let` and the lone `=`
                    // that opens the initialiser: one name, or a pattern —
                    // `let [a, b] = …`, `let Some(v) = … else { … }`, `let P { x,
                    // y: only } = …`. Every name the pattern binds is a def-site
                    // name, so every one of them is renamed here and every use of
                    // one after the statement is rewritten to the fresh name; a
                    // name from a metavariable is the caller's and is left alone.
                    let Some(equal) = (at + 1..end).find(|index| is_lone_equals(items, *index)) else {
                        out.push(items[at].clone());
                        at += 1;
                        continue;
                    };
                    let mut pattern = Vec::new();
                    let mut binds = Vec::new();
                    self.rename_bindings(&items[at + 1..equal], false, false, &mut pattern, &mut binds);
                    // `_` binds no name, so nothing is renamed for it: rewriting it
                    // into a named binding would turn a discard into a move, move a
                    // temporary's drop to the end of the block, and capture every
                    // later bare `_` in the scope.
                    // A `let … else` block is part of the initialiser's tokens here,
                    // and it reads the names that were in scope before this
                    // statement — never the pattern's, which are not bound until it
                    // succeeds.
                    let rest = self.rewrite(&items[equal..end], scope, literal_body);
                    out.push(items[at].clone());
                    out.extend(pattern);
                    out.extend(rest);
                    if end < items.len() {
                        out.push(items[end].clone());
                    }
                    scope.extend(binds);
                    at = end + 1;
                }
                // A closure's parameters are bindings a transcriber writes: `|x| …`
                // shadows the caller's `x` exactly as a `let` does, and rustc's
                // hygiene keeps them apart. A parameter list is renamed here when it
                // is a list of names, and refused when it destructures, because a
                // pattern a transcriber writes is refused by name elsewhere too.
                Transcriber::Token(TokenTree::Punct(bar))
                    if bar.as_char() == '|'
                        && !matches!(at.checked_sub(1).and_then(|back| items.get(back)), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '|') =>
                {
                    let close = (at + 1..items.len()).find(|index| {
                        matches!(items.get(*index), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '|')
                    });
                    match close {
                        Some(close) if close > at + 1 || at + 1 == close => {
                            out.push(items[at].clone());
                            let mut cursor = at + 1;
                            // Only the name that opens a parameter is a binding: the
                            // type after its `:` is a type.
                            let mut expect_name = true;
                            // A comma separates parameters only outside a generic
                            // list: `|p: Pair<i64, i64>|` has one parameter.
                            let mut angles = 0usize;
                            if pop_at.is_none() {
                                pop_at = Some((scope.len(), true));
                            }
                            while cursor < close {
                                match items.get(cursor) {
                                    Some(Transcriber::Token(TokenTree::Ident(word))) if word == "mut" => {
                                        out.push(items[cursor].clone());
                                        cursor += 1;
                                    }
                                    Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '<' => {
                                        angles += 1;
                                        out.push(items[cursor].clone());
                                        cursor += 1;
                                    }
                                    Some(Transcriber::Token(TokenTree::Punct(p)))
                                        if p.as_char() == '>' && angles > 0 =>
                                    {
                                        angles -= 1;
                                        out.push(items[cursor].clone());
                                        cursor += 1;
                                    }
                                    Some(Transcriber::Token(TokenTree::Punct(p)))
                                        if p.as_char() == ',' && angles == 0 =>
                                    {
                                        expect_name = true;
                                        out.push(items[cursor].clone());
                                        cursor += 1;
                                    }
                                    Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':' => {
                                        expect_name = false;
                                        out.push(items[cursor].clone());
                                        cursor += 1;
                                    }
                                    Some(Transcriber::Token(TokenTree::Ident(name))) if expect_name => {
                                        let fresh = self.name(name);
                                        out.push(Transcriber::Token(TokenTree::Ident(fresh.clone())));
                                        scope.push((name.to_string(), fresh.to_string()));
                                        expect_name = false;
                                        cursor += 1;
                                    }
                                    Some(item @ Transcriber::Group { .. }) => {
                                        // Only a group where the *name* belongs is a
                                        // destructuring pattern; after a `:` it is the
                                        // parameter's type.
                                        if expect_name {
                                            self.refused.get_or_insert_with(|| {
                                                "a closure whose parameter destructures is not implemented in this build: \
                                                 the pattern it writes would need renaming with it"
                                                    .to_owned()
                                            });
                                        }
                                        out.push(item.clone());
                                        cursor += 1;
                                    }
                                    Some(item) => {
                                        out.push(item.clone());
                                        cursor += 1;
                                    }
                                    None => break,
                                }
                            }
                            out.push(items[close].clone());
                            at = close + 1;
                            // `|x: i64| -> Pair<i64, i64> { … }`: the arrow's type is
                            // not a parameter list, so its commas do not separate
                            // parameters; the body's brace ends their scope, and the
                            // brace arm below rewrites that body with them in scope.
                            if let Some((mark, _)) = pop_at {
                                if matches!(items.get(at), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '-')
                                    && matches!(items.get(at + 1), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '>')
                                {
                                    pop_at = Some((mark, false));
                                }
                            }
                        }
                        _ => {
                            out.push(items[at].clone());
                            at += 1;
                        }
                    }
                }
                // The end of a statement or of an argument, or the body a `fn`'s
                // parameters belong to, gives the enclosing sequence its scope back.
                Transcriber::Token(TokenTree::Punct(p)) if p.as_char() == ';' || p.as_char() == ',' => {
                    let ends = match pop_at {
                        Some((_, at_comma)) => p.as_char() == ';' || at_comma,
                        None => false,
                    };
                    if ends {
                        if let Some((mark, _)) = pop_at.take() {
                            scope.truncate(mark);
                        }
                    }
                    out.push(items[at].clone());
                    at += 1;
                }
                // A loop label is a name a transcriber *binds*, exactly as a `let`
                // is, and rustc's mixed-site hygiene gives it the definition's
                // context: the `'outer` in `'outer: loop { … }` a transcriber writes
                // is invisible to a `break 'outer` the call site wrote, and a
                // `break 'outer` the transcriber writes reaches only a label the
                // transcriber also wrote. This build carries no context, so the name
                // carries it instead: a label the transcriber defines is made unique
                // per expansion and every `break`/`continue` in the same transcriber
                // that names it is rewritten to the fresh name. A label the
                // transcriber does not define keeps its spelling and resolves where
                // the program's text puts it, which is where every free name in a
                // transcriber already resolves.
                Transcriber::Token(TokenTree::Punct(tick))
                    if tick.as_char() == '\''
                        && matches!(items.get(at + 1), Some(Transcriber::Token(TokenTree::Ident(_)))) =>
                {
                    let Some(Transcriber::Token(TokenTree::Ident(written))) = items.get(at + 1) else { unreachable!() };
                    // A definition is `'name:` in front of a loop's head. A lifetime
                    // anywhere else — `&'a u8`, `fn f<'a>`, the bound in `where 'a:
                    // 'b` — names a type and keeps its spelling.
                    let defines = matches!(items.get(at + 2), Some(Transcriber::Token(TokenTree::Punct(colon))) if colon.as_char() == ':')
                        && matches!(items.get(at + 3), Some(Transcriber::Token(TokenTree::Ident(head))) if matches!(head.to_string().as_str(), "loop" | "while" | "for"));
                    // A label a jump names. `'name` on a `break` or a `continue` is
                    // always a label, never a lifetime.
                    let jump = at.checked_sub(1).and_then(|back| items.get(back));
                    let uses = matches!(jump, Some(Transcriber::Token(TokenTree::Ident(word))) if matches!(word.to_string().as_str(), "break" | "continue"));
                    // Labels live in `scope` under their own `'`, which no identifier
                    // can spell, so a label and a local of the same name keep apart.
                    let key = format!("'{written}");
                    if defines {
                        let fresh = self.name(written);
                        scope.push((key, fresh.to_string()));
                        out.push(items[at].clone());
                        out.push(Transcriber::Token(TokenTree::Ident(fresh)));
                        at += 2;
                        continue;
                    }
                    out.push(items[at].clone());
                    match uses.then(|| scope.iter().rev().find(|(name, _)| name == &key).map(|(_, fresh)| fresh.clone())).flatten() {
                        Some(fresh) => out.push(Transcriber::Token(TokenTree::Ident(proc_macro2::Ident::new(&fresh, written.span())))),
                        None => out.push(items[at + 1].clone()),
                    }
                    at += 2;
                }
                // A `match` the transcriber writes: each arm's pattern binds
                // def-site names the body reads, and renaming both keeps the
                // caller's tokens in the scrutinee out of their scope. The
                // scrutinee itself is rewritten normally, then the first brace
                // group that holds an arm arrow is the arm list.
                Transcriber::Token(TokenTree::Ident(word)) if word == "match" => {
                    out.push(items[at].clone());
                    at += 1;
                    while at < items.len() {
                        if let Transcriber::Group { delim: Delimiter::Brace, items: inside } = &items[at] {
                            if find_arrow(inside).is_some() {
                                let mut arms = Vec::new();
                                self.rewrite_match_arms(inside, scope, &mut arms);
                                out.push(Transcriber::Group { delim: Delimiter::Brace, items: arms });
                                at += 1;
                                break;
                            }
                        }
                        let mut rewritten = self.rewrite(std::slice::from_ref(&items[at]), scope, false);
                        out.append(&mut rewritten);
                        at += 1;
                    }
                }
                Transcriber::Token(TokenTree::Ident(word)) if word == "fn" => {
                    out.push(items[at].clone());
                    at += 1;
                    if let Some(item @ Transcriber::Token(TokenTree::Ident(_))) = items.get(at) {
                        out.push(item.clone());
                        at += 1;
                    }
                    // The parameter list is the first parenthesis group after the
                    // name; the body follows it in this same sequence, so a
                    // parameter stays in scope for the rest of the walk.
                    if let Some(index) = (at..items.len())
                        .find(|index| matches!(items.get(*index), Some(Transcriber::Group { delim: Delimiter::Parenthesis, .. })))
                    {
                        if let Some(Transcriber::Group { delim, items: inside }) = items.get(index) {
                            if pop_at.is_none() {
                                // A `fn`'s parameters end at its body, never at a
                                // comma: a return type may carry one.
                                pop_at = Some((scope.len(), false));
                            }
                            let mut params = Vec::with_capacity(inside.len());
                            let mut cursor = 0usize;
                            while cursor < inside.len() {
                                let item = &inside[cursor];
                                if let Transcriber::Token(TokenTree::Ident(word)) = item {
                                    let colon = matches!(inside.get(cursor + 1), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':');
                                    // `Self::Buffer` opens a path, not a parameter: a
                                    // `::` is two colons, so the name before it names a
                                    // type the impl already has and keeps its spelling.
                                    let path = matches!(inside.get(cursor + 2), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':');
                                    if colon && !path && word != "mut" && word != "self" {
                                        let fresh = self.name(word);
                                        scope.push((word.to_string(), fresh.to_string()));
                                        params.push(Transcriber::Token(TokenTree::Ident(fresh)));
                                        cursor += 1;
                                        continue;
                                    }
                                }
                                params.push(item.clone());
                                cursor += 1;
                            }
                            while at < index {
                                out.push(items[at].clone());
                                at += 1;
                            }
                            out.push(Transcriber::Group { delim: *delim, items: params });
                            at = index + 1;
                        }
                    }
                }
                Transcriber::Token(TokenTree::Ident(word)) => {
                    // Three positions where a word is not the binding and must not
                    // be renamed: after `.` or `::` it is a field, a method or a
                    // path segment; and when it opens a struct literal (`P { x: … }`)
                    // it is a label. A bound name that *receives* a method call
                    // (`x.go()`) or fills a field (`P { x: val }`) is none of these
                    // and is renamed.
                    let punctuation = |index: usize| match index.checked_sub(1).and_then(|back| items.get(back)) {
                        Some(Transcriber::Token(TokenTree::Punct(p))) => Some((p.as_char(), p.spacing())),
                        _ => None,
                    };
                    let previous = punctuation(at);
                    // `.name` is a field or method and `::name` a path segment; a
                    // bare `name: value` is a struct-literal *value* and does get
                    // renamed, while the label before the colon does not.
                    // A `::` is two `:` twice: the second is the one before the
                    // segment and it is Alone, so the pair is what names the path.
                    let after_double_colon = matches!(previous, Some((':', _)))
                        && matches!(
                            at.checked_sub(2).and_then(|back| items.get(back)),
                            Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':'
                        );
                    // A `.` that follows another `.` is a range, and the word after
                    // it is an operand, not a field.
                    let dot_dot = matches!(previous, Some(('.', _)))
                        && matches!(
                            at.checked_sub(2).and_then(|back| items.get(back)),
                            Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '.'
                        );
                    let member = (matches!(previous, Some(('.', _))) && !dot_dot) || after_double_colon;
                    // A label opens a brace group's stream or follows a comma in
                    // one, and the colon after it is never part of a `::`.
                    let starts = previous.is_none() || matches!(previous, Some((',', _)));
                    let label = starts
                        && matches!(items.get(at + 1), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ':' && p.spacing() == proc_macro2::Spacing::Alone);
                    // A field shorthand — `P { x }` — is both a label and a use.
                    // The label keeps the name the program wrote, so the shorthand
                    // is spelled out as `x: x__macro…` rather than renamed whole.
                    let shorthand = literal_body
                        && starts
                        && match items.get(at + 1) {
                            None => true,
                            Some(Transcriber::Token(TokenTree::Punct(p))) => p.as_char() == ',',
                            _ => false,
                        };
                    let renamed = match member || label {
                        true => None,
                        false => scope.iter().rev().find(|(written, _)| written == &word.to_string()).map(|(_, fresh)| fresh.clone()),
                    };
                    match (renamed, shorthand) {
                        (Some(fresh), true) => {
                            out.push(items[at].clone());
                            out.push(Transcriber::Token(TokenTree::Punct(proc_macro2::Punct::new(':', proc_macro2::Spacing::Alone))));
                            out.push(Transcriber::Token(TokenTree::Ident(proc_macro2::Ident::new(&fresh, word.span()))));
                        }
                        (Some(fresh), false) => {
                            out.push(Transcriber::Token(TokenTree::Ident(proc_macro2::Ident::new(&fresh, word.span()))))
                        }
                        (None, _) => out.push(items[at].clone()),
                    }
                    at += 1;
                }
                // `kv! { … }` is a macro invocation written with braces: its body is
                // that macro's tokens, and renaming a name inside it would change
                // what the inner matcher sees. Left exactly as written when it names
                // nothing this expansion binds, and refused when it does, because
                // rustc resolves such a name by context and this build can only
                // rename it or not.
                Transcriber::Group { delim: Delimiter::Brace, items: inside }
                    if matches!(at.checked_sub(1).and_then(|back| items.get(back)), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == '!') =>
                {
                    if let Some(name) = ambiguous_shorthand(inside, scope) {
                        self.refused.get_or_insert_with(|| {
                            format!(
                                "a macro call in a transcriber whose braces name `{name}`, which this expansion \
                                 binds, is not implemented in this build: the inner macro has to see the name \
                                 as written and the binding has to move with its rename"
                            )
                        });
                    }
                    let rewritten = self.rewrite(inside, scope, literal_body);
                    out.push(Transcriber::Group { delim: Delimiter::Brace, items: rewritten });
                    at += 1;
                }
                Transcriber::Group { delim: Delimiter::Brace, items: inside } => {
                    let mut inner = scope.clone();
                    let literal = match opens_a_struct_literal(items, at, &self.kinds) {
                        Some(literal) => literal,
                        // The head does not decide the brace. If a name this
                        // expansion bound sits alone in it, the two readings differ
                        // and neither is safe to pick, so the shape is refused.
                        None => match ambiguous_shorthand(inside, scope) {
                            Some(name) => {
                                self.refused.get_or_insert_with(|| {
                                    format!(
                                        "a brace holding `{name}` alone is not implemented in this build when the \
                                         tokens in front of it do not say whether it is a struct literal's field \
                                         list or a block, because the two readings rename different tokens; write \
                                         the field out as `{name}: {name}`, or bind a different name"
                                    )
                                });
                                false
                            }
                            None => false,
                        },
                    };
                    let rewritten = self.rewrite(inside, &mut inner, literal);
                    out.push(Transcriber::Group { delim: Delimiter::Brace, items: rewritten });
                    // A `fn`'s parameters are in scope for its body and no further,
                    // and an item-level transcriber has no `;` to end them with.
                    if let Some((mark, _)) = pop_at.take() {
                        scope.truncate(mark);
                    }
                    at += 1;
                }
                Transcriber::Group { delim, items: inside } => {
                    let rewritten = self.rewrite(inside, scope, false);
                    out.push(Transcriber::Group { delim: *delim, items: rewritten });
                    at += 1;
                }
                Transcriber::Repeat { items: inside, sep, op } => {
                    let rewritten = self.rewrite(inside, scope, literal_body);
                    out.push(Transcriber::Repeat { items: rewritten, sep: sep.clone(), op: *op });
                    at += 1;
                }
                other => {
                    out.push(other.clone());
                    at += 1;
                }
            }
        }
        scope.truncate(depth);
        out
    }

    /// One `match` arm list as a transcriber wrote it: each arm's pattern names
    /// are renamed before its guard and body are rewritten, so the caller's
    /// tokens in the scrutinee keep their own spelling.
    fn rewrite_match_arms(&mut self, inside: &[Transcriber], scope: &[(String, String)], out: &mut Vec<Transcriber>) {
        let mut at = 0usize;
        let mut start = 0usize;
        while at <= inside.len() {
            let comma = matches!(inside.get(at), Some(Transcriber::Token(TokenTree::Punct(p))) if p.as_char() == ',');
            if at == inside.len() || comma {
                if at > start {
                    self.rewrite_match_arm(&inside[start..at], scope, out);
                }
                if at < inside.len() {
                    out.push(inside[at].clone());
                }
                start = at + 1;
            }
            at += 1;
        }
    }

    fn rewrite_match_arm(&mut self, arm: &[Transcriber], scope: &[(String, String)], out: &mut Vec<Transcriber>) {
        let Some(arrow) = find_arrow(arm) else {
            let mut outer = scope.to_vec();
            out.extend(self.rewrite(arm, &mut outer, false));
            return;
        };
        let guard = (0..arrow).find(|index| matches!(arm.get(*index), Some(Transcriber::Token(TokenTree::Ident(word))) if word == "if"));
        let pattern_end = guard.unwrap_or(arrow);
        let mut pattern = Vec::new();
        let mut binds = Vec::new();
        self.rename_bindings(&arm[..pattern_end], false, true, &mut pattern, &mut binds);
        out.extend(pattern);
        let mut inner = scope.to_vec();
        inner.extend(binds);
        out.extend(self.rewrite(&arm[pattern_end..], &mut inner, false));
    }
}

/// The position of a top-level `=>` in one match arm's tokens.
fn find_arrow(items: &[Transcriber]) -> Option<usize> {
    for at in 0..items.len().saturating_sub(1) {
        if let (Some(Transcriber::Token(TokenTree::Punct(equal))), Some(Transcriber::Token(TokenTree::Punct(gt)))) =
            (items.get(at), items.get(at + 1))
        {
            if equal.as_char() == '=' && gt.as_char() == '>' {
                return Some(at);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition(src: &str) -> Definition {
        let file: syn::File = syn::parse_str(src).expect("the definition parses");
        let syn::Item::Macro(item) = &file.items[0] else { panic!("a macro item") };
        Definition::read(&item.ident.as_ref().expect("a name").to_string(), Span::DUMMY, item.mac.tokens.clone())
    }

    fn expand(src: &str, invocation: &str) -> Result<String, Failure> {
        let definition = definition(src);
        let tokens: TokenStream = invocation.parse().expect("the invocation tokenizes");
        definition.expand(tokens, 0, &mut Vec::new()).map(|out| out.to_string())
    }

    #[test]
    fn a_literal_matcher_and_an_expression_fragment_transcribe() {
        assert_eq!(expand("macro_rules! m { (add $a:expr, $b:expr) => { $a + $b } }", "add 1, 2").unwrap(), "1 + 2");
    }

    #[test]
    fn the_longest_expression_a_fragment_can_take_is_the_one_it_takes() {
        // `1 + 2` is one expression; the whole stream is one too. The rest of the
        // matcher decides where the fragment stops, which is what backtracking is for.
        // The substitution is grouped, as rustc's invisible delimiters are, so the
        // fragment keeps its own precedence: `3 - (1 + 2)`, never `3 - 1 + 2`.
        assert_eq!(expand("macro_rules! m { ($a:expr, $b:expr) => { $b - $a } }", "1 + 2, 3").unwrap(), "3 - (1 + 2)");
        assert_eq!(expand("macro_rules! m { ($e:expr) => { $e * 2 } }", "1 + 1").unwrap(), "(1 + 1) * 2");
        // A single token needs no group, so the common shape stays as written.
        assert_eq!(expand("macro_rules! m { ($e:expr) => { $e * 2 } }", "3").unwrap(), "3 * 2");
    }

    #[test]
    fn a_repetition_takes_every_element_and_writes_the_separator_between_them() {
        let src = "macro_rules! m { ($($x:expr),*) => { f($($x),*) } }";
        assert_eq!(expand(src, "1, 2, 3").unwrap(), "f (1 , 2 , 3)");
        assert_eq!(expand(src, "").unwrap(), "f ()");
        // rustc rejects a trailing separator for `$( … ),*`; so does this.
        assert!(expand(src, "1, 2,").is_err(), "a trailing separator is rustc's error, not a match");
    }

    #[test]
    fn an_optional_trailing_comma_is_a_repetition_of_its_own() {
        let src = "macro_rules! m { ($($x:expr),* $(,)?) => { f($($x),*) } }";
        assert_eq!(expand(src, "1, 2,").unwrap(), "f (1 , 2)");
        assert_eq!(expand(src, "1, 2").unwrap(), "f (1 , 2)");
    }

    #[test]
    fn a_one_or_more_repetition_needs_one() {
        let src = "macro_rules! m { ($($x:ident),+) => { $($x)+ } }";
        assert!(expand(src, "").is_err());
        assert!(expand(src, "a b").is_err(), "one name and no separator is not two iterations");
        assert_eq!(expand(src, "a, b").unwrap(), "a b");
    }

    #[test]
    fn a_repetition_with_no_separator_takes_every_element() {
        // The follow-set filter must not collapse to "end of input" here: without a
        // separator and without anything after the repetition, an element may end
        // at any boundary, and only trying them finds the three elements.
        assert_eq!(expand("macro_rules! m { ($($e:expr)*) => { f($($e)*) } }", "1 2 3").unwrap(), "f (1 2 3)");
        assert_eq!(expand("macro_rules! m { ($($e:expr)+) => { f($($e)+) } }", "1 2").unwrap(), "f (1 2)");
        assert_eq!(expand("macro_rules! m { ($($t:ty)*) => { g($($t)*) } }", "u8 u16").unwrap(), "g (u8 u16)");
        assert_eq!(expand("macro_rules! m { ($($p:pat)*) => { h($($p)*) } }", "a b").unwrap(), "h (a b)");
        // A separator, then a literal token after the repetition.
        assert_eq!(expand("macro_rules! m { ($($e:expr),* ;) => { f($($e),*) } }", "1, 2;").unwrap(), "f (1 , 2)");
    }

    #[test]
    fn a_rename_rewrites_a_bound_name_that_receives_or_fills() {
        // The other half of the member rules: a bound name used as a receiver or
        // as a field's value is a use of the binding, and has to move with it.
        assert_eq!(
            expand("macro_rules! m { ($s:expr) => {{ let x = $s; x.go() }} }", "s").unwrap(),
            "{ let x__macro0_1 = s ; x__macro0_1 . go () }"
        );
        assert_eq!(
            expand("macro_rules! m { ($v:expr) => {{ let val = $v; P { n: val } }} }", "4").unwrap(),
            "{ let val__macro0_1 = 4 ; P { n : val__macro0_1 } }"
        );
        assert_eq!(
            expand("macro_rules! m { () => {{ let x = P { n: 5 }; x.n }} }", "").unwrap(),
            "{ let x__macro0_1 = P { n : 5 } ; x__macro0_1 . n }"
        );
    }

    #[test]
    fn a_function_parameters_name_is_renamed_and_its_self_path_is_not() {
        // The name a `fn` in a transcriber declares is the macro's own, and so is the
        // receiver's. `&mut Self::Buffer` is neither: `Self` opens a path, and the
        // `::` after it is what tells the walk that this colon does not introduce a
        // parameter's type.
        assert_eq!(
            expand(
                "macro_rules! m { ($t:ty) => { impl S for $t { fn write(self, buf: &mut Self::Buffer) {} } } }",
                "u8"
            )
            .unwrap(),
            "impl S for u8 { fn write (self , buf__macro0_1 : & mut Self :: Buffer) { } }"
        );
    }

    #[test]
    fn a_let_pattern_in_a_transcriber_binds_def_site_names() {
        // Every name the pattern binds is the macro's own: it is renamed per
        // expansion, so the caller's `a`, `b`, `v` and `x` are different names.
        assert_eq!(
            expand("macro_rules! m { ($v:expr) => {{ let [a, b] = $v; a + b }} }", "[1, 2]").unwrap(),
            "{ let [a__macro0_1 , b__macro0_2] = [1 , 2] ; a__macro0_1 + b__macro0_2 }"
        );
        assert_eq!(
            expand("macro_rules! m { ($e:expr) => {{ let Some(v) = $e else { return 0; }; v }} }", "o").unwrap(),
            "{ let Some (v__macro0_1) = o else { return 0 ; } ; v__macro0_1 }"
        );
        // A struct pattern renames the bindings, spells a shorthand out, and leaves
        // the path and the field names as written.
        assert_eq!(
            expand("macro_rules! m { ($p:expr) => {{ let P { x, y: only } = $p; x + only }} }", "q").unwrap(),
            "{ let P { x : x__macro0_1 , y : only__macro0_2 } = q ; x__macro0_1 + only__macro0_2 }"
        );
        // `P { x }` is a field and a binding at once.
        assert_eq!(
            expand("macro_rules! m { ($p:expr) => {{ let P { x } = $p; x }} }", "q").unwrap(),
            "{ let P { x : x__macro0_1 } = q ; x__macro0_1 }"
        );
        // A type annotation after the pattern does not stop the binding being
        // renamed.
        assert_eq!(
            expand("macro_rules! m { ($e:expr) => {{ let x: i64 = $e; x }} }", "3").unwrap(),
            "{ let x__macro0_1 : i64 = 3 ; x__macro0_1 }"
        );
        // A name the caller passes as a metavariable is the caller's: it is
        // spliced as written.
        assert_eq!(
            expand("macro_rules! m { ($p:pat, $v:expr) => {{ let $p = $v; }} }", "q, 1").unwrap(),
            "{ let q = 1 ; }"
        );
    }

    #[test]
    fn the_literals_a_transcriber_wrote_are_reported_with_the_expansion() {
        // The parse that follows needs them to tell a format string the macro wrote
        // from one a call site passed in.
        let mut literals = Vec::new();
        definition("macro_rules! m { ($s:literal) => { println!($s, \"and {n}\"); } }")
            .expand("\"caller\"".parse().expect("a literal"), 0, &mut literals)
            .expect("expands");
        assert_eq!(literals, vec!["and {n}".to_owned()], "the caller's literal is not the transcriber's");
    }

    #[test]
    fn a_brace_the_head_cannot_decide_is_refused_not_picked() {
        // A `:tt` head stands for one token whose shape this cannot see, so nothing
        // says whether the brace is a field list or a block, and the two readings
        // rename differently.
        let binds = definition("macro_rules! m { ($t:tt) => {{ let n = 1; $t { n } }} }");
        let path: TokenStream = "P".parse().expect("a path");
        match binds.expand(path.clone(), 0, &mut Vec::new()) {
            Err(Failure::Unsupported(message)) => assert!(message.contains("`n`"), "{message}"),
            other => panic!("{other:?}"),
        }
        // Writing the field out answers the question, and so does a path in front.
        assert!(definition("macro_rules! m { ($t:tt) => {{ let n = 1; $t { n: n } }} }")
            .expand(path, 0, &mut Vec::new())
            .is_ok());
        assert_eq!(
            expand("macro_rules! m { () => {{ let n = 2; P { n } }} }", "").unwrap(),
            "{ let n__macro0_1 = 2 ; P { n : n__macro0_1 } }"
        );
        // An `:ident` head DOES decide the brace — a name cannot take a block — so
        // `$name { n }` reads as a field list and the shorthand is written out, the
        // same as the explicit `P { n }` above.
        assert_eq!(
            expand("macro_rules! m { ($name:ident) => {{ let n = 2; $name { n } }} }", "P").unwrap(),
            "{ let n__macro0_1 = 2 ; P { n : n__macro0_1 } }"
        );
    }

    #[test]
    fn a_shorthand_after_a_keyword_still_reads_as_a_field_list() {
        // `return P { n }` is a literal in an operand, not a block the keyword opens,
        // and the discriminant of a `match` in front of the brace is a path too.
        assert_eq!(
            expand("macro_rules! m { () => {{ let n = 9; return P { n }.n; }} }", "").unwrap(),
            "{ let n__macro0_1 = 9 ; return P { n : n__macro0_1 } . n ; }"
        );
        assert_eq!(
            expand("macro_rules! m { () => {{ let n = 1; if n > 0 { n } else { 0 } }} }", "").unwrap(),
            "{ let n__macro0_1 = 1 ; if n__macro0_1 > 0 { n__macro0_1 } else { 0 } }"
        );
    }

    #[test]
    fn a_closure_parameter_ends_at_the_argument_it_belongs_to() {
        // The closure's `x` is its own; the `x` in the next argument is the one the
        // statement bound, so the two fresh names must differ and the argument must
        // not take the parameter's.
        assert_eq!(
            expand("macro_rules! m { ($e:expr) => {{ let x = 10; g(|x: i64| x + 1, x + $e) }} }", "1").unwrap(),
            "{ let x__macro0_1 = 10 ; g (| x__macro0_2 : i64 | x__macro0_2 + 1 , x__macro0_1 + 1) }"
        );
    }

    #[test]
    fn a_closure_parameter_survives_the_types_around_it() {
        // A comma inside a generic type is not a separator between parameters, and
        // the comma in a return type is not the end of them: the body's `x` is the
        // parameter's, and the parameter's type keeps its own names.
        assert_eq!(
            expand(
                "macro_rules! m { () => {{ let f = |x: Pair<i64, i64>| -> Pair<i64, i64> { Pair { a: x, b: 2 } }; f(3) }} }",
                ""
            )
            .unwrap(),
            "{ let f__macro0_1 = | x__macro0_2 : Pair < i64 , i64 >| -> Pair < i64 , i64 > { Pair { a : x__macro0_2 , b : 2 } } ; f__macro0_1 (3) }"
        );
    }

    #[test]
    fn a_binding_inside_a_repetition_is_refused_by_name() {
        let call: TokenStream = "1, 2".parse().expect("a call");
        let binds = definition("macro_rules! m { ($($v:expr),*) => { $( let x = $v; )* x } }");
        match binds.expand(call.clone(), 0, &mut Vec::new()) {
            Err(Failure::Unsupported(message)) => assert!(message.contains("`x`"), "{message}"),
            other => panic!("{other:?}"),
        }
        // A repetition that binds nothing is untouched, and a discard binds nothing.
        assert!(definition("macro_rules! m { ($($v:expr),*) => { $( $v )* } }").expand(call.clone(), 0, &mut Vec::new()).is_ok());
        assert!(definition("macro_rules! m { ($($v:expr),*) => { $( let _ = $v; )* 0 } }")
            .expand(call, 0, &mut Vec::new())
            .is_ok());
    }

    #[test]
    fn a_rebinding_reads_the_binding_it_shadows() {
        // The initialiser of the second `let` must see the first binding, not the
        // one the same statement introduces.
        assert_eq!(
            expand("macro_rules! m { () => {{ let x = 10; let x = x + 1; x }} }", "").unwrap(),
            "{ let x__macro0_1 = 10 ; let x__macro0_2 = x__macro0_1 + 1 ; x__macro0_2 }"
        );
    }

    #[test]
    fn a_field_shorthand_keeps_its_label_and_renames_its_value() {
        assert_eq!(
            expand("macro_rules! m { () => {{ let n = 5; P { n } }} }", "").unwrap(),
            "{ let n__macro0_1 = 5 ; P { n : n__macro0_1 } }"
        );
        // The same lone name as a block's tail expression is the binding itself.
        assert_eq!(
            expand("macro_rules! m { () => {{ let n = 5; { n } }} }", "").unwrap(),
            "{ let n__macro0_1 = 5 ; { n__macro0_1 } }"
        );
        // A name this expansion does not bind is left exactly as written.
        assert_eq!(
            expand("macro_rules! m { ($v:expr) => { P { v: $v } } }", "1").unwrap(),
            "P { v : 1 }"
        );
    }

    #[test]
    fn a_rename_leaves_fields_methods_and_labels_alone() {
        // A name after `.` or before `:` is a member, not the binding: renaming it
        // would produce `s . x__macro…` and a program rustc accepts would fail.
        assert_eq!(
            expand("macro_rules! m { ($s:expr) => {{ let x = $s.x; x }} }", "s").unwrap(),
            "{ let x__macro0_1 = s . x ; x__macro0_1 }"
        );
        assert_eq!(
            expand("macro_rules! m { ($v:expr) => { P { x: $v } } }", "2").unwrap(),
            "P { x : 2 }"
        );
        // The same label with the binding's own name: the label stays, the value
        // that fills it is renamed.
        assert_eq!(
            expand("macro_rules! m { ($v:expr) => {{ let x = $v; P { x: x }.x }} }", "2").unwrap(),
            "{ let x__macro0_1 = 2 ; P { x : x__macro0_1 } . x }"
        );
        assert_eq!(
            expand("macro_rules! m { ($s:expr) => {{ let go = $s.go(); go }} }", "s").unwrap(),
            "{ let go__macro0_1 = s . go () ; go__macro0_1 }"
        );
    }

    #[test]
    fn a_label_a_transcriber_defines_is_renamed_and_its_jumps_move_with_it() {
        // `'outer` is the transcriber's own name, so it moves with the expansion:
        // a `break 'outer` the *call site* wrote no longer names it, which is
        // rustc's E0426, and the expansion's own `break 'outer` still does.
        assert_eq!(
            expand("macro_rules! m { ($($b:tt)*) => { 'outer: loop { $($b)* } } }", "break 'outer;").unwrap(),
            "'outer__macro0_1 : loop { break 'outer ; }"
        );
        // A label the transcriber only *reads* is a free name, like every other
        // free name in a transcriber: it keeps its spelling and resolves where the
        // call site put it.
        assert_eq!(
            expand("macro_rules! m { () => { loop { break 'other; } } }", "").unwrap(),
            "loop { break 'other ; }"
        );
        // A label and a local of the same name are different names, and both move.
        assert_eq!(
            expand("macro_rules! m { ($v:expr) => {{ let x = $v; 'x: loop { break 'x; } }} }", "1").unwrap(),
            "{ let x__macro0_1 = 1 ; 'x__macro0_2 : loop { break 'x__macro0_2 ; } }"
        );
        // A lifetime is not a label: a struct's own name, a reference and a
        // `where` bound keep their spelling, because none of them is a loop's head.
        assert_eq!(
            expand("macro_rules! m { () => { struct S<'a> { r: &'a u8 } } }", "").unwrap(),
            "struct S <'a > { r : &'a u8 }"
        );
        assert_eq!(
            expand("macro_rules! m { () => { fn f<'a, 'b>() where 'a: 'b {} } }", "").unwrap(),
            "fn f <'a , 'b > () where 'a : 'b { }"
        );
    }

    #[test]
    fn two_arms_are_tried_in_order_and_the_first_match_wins() {
        let src = "macro_rules! m { () => { zero }; ($x:expr) => { one }; ($($x:expr),*) => { many } }";
        assert_eq!(expand(src, "").unwrap(), "zero");
        assert_eq!(expand(src, "7").unwrap(), "one");
        assert_eq!(expand(src, "7, 8").unwrap(), "many");
    }

    #[test]
    fn nested_repetition_runs_the_inner_one_per_outer_iteration() {
        let src = "macro_rules! m { ($($($x:ident)*),*; ) => { $($($x)*),* } }";
        assert_eq!(expand(src, "a b, c;").unwrap(), "a b , c");
    }

    #[test]
    fn a_group_in_a_matcher_matches_a_group_of_the_same_delimiter() {
        let src = "macro_rules! m { ([$x:expr] $y:expr) => { $x * $y } }";
        assert_eq!(expand(src, "[3] 4").unwrap(), "3 * 4");
        assert!(expand(src, "(3) 4").is_err());
    }

    #[test]
    fn a_scanned_fragment_binds_one_token_tree_and_an_identifier_binds_one_name() {
        let src = "macro_rules! m { ($t:tt $i:ident) => { $t $i } }";
        assert_eq!(expand(src, "(1 + 2) x").unwrap(), "(1 + 2) x");
        assert!(expand(src, "1 x").is_ok());
    }

    #[test]
    fn a_match_arm_pattern_binds_a_fresh_name_and_leaves_the_scrutinee_alone() {
        let out = expand(
            "macro_rules! ok { ($e:expr) => { match $e { Ok(val) => val, Err(err) => return Err(err) } } }",
            "f(val)",
        )
        .unwrap();
        assert!(out.contains("Ok (val__macro0_1)"), "{out}");
        assert!(out.contains("Ok (val__macro0_1) => val__macro0_1"), "{out}");
        assert!(out.contains("f (val)"), "the caller's token keeps its spelling: {out}");
        assert!(out.contains("Err (err__macro0_2) => return Err (err__macro0_2)"), "{out}");
        let some = expand(
            "macro_rules! some { ($e:expr) => { match $e { Some(val) => val, None => { return None; } } } }",
            "f(val)",
        )
        .unwrap();
        assert!(some.contains("Some (val__macro0_1) => val__macro0_1"), "{some}");
        assert!(some.contains("None =>"), "a unit variant is a path, not a binding: {some}");
    }

    #[test]
    fn a_pattern_fragment_matches_a_pattern_a_type_fragment_a_type() {
        assert_eq!(
            expand("macro_rules! m { ($p:pat) => { match v { $p => 1, _ => 0 } } }", "Some(x)").unwrap(),
            // A pattern is spliced as written: the pattern layer here does not accept
            // a parenthesised group where rustc's invisible delimiters would be.
            "match v { Some (x) => 1 , _ => 0 }"
        );
        // The transcriber's own `v` is renamed per expansion: rustc's hygiene keeps
        // it away from a `v` at the call site, and so does this.
        assert_eq!(expand("macro_rules! m { ($t:ty) => { let v: $t = 1; } }", "u8").unwrap(), "let v__macro0_1 : u8 = 1 ;");
    }

    #[test]
    fn a_lifetime_fragment_binds_the_tick_and_the_name() {
        assert_eq!(
            expand("macro_rules! m { ($l:lifetime) => { & $l u8 } }", "'a").unwrap(),
            "& 'a u8"
        );
        assert_eq!(
            expand("macro_rules! m { ($l:lifetime, $i:ident) => { $i $l } }", "'static, x").unwrap(),
            "x 'static"
        );
        assert!(expand("macro_rules! m { ($l:lifetime) => { $l } }", "a").is_err());
        assert!(expand("macro_rules! m { ($l:lifetime) => { $l } }", "'a 'b").is_err());
    }

    #[test]
    fn no_arm_that_matches_reports_every_matcher_it_had() {
        let src = "macro_rules! m { () => { a }; ($x:expr) => { b } }";
        match expand(src, "1, 2") {
            Err(Failure::NoRule { expected, found }) => {
                assert_eq!(expected.len(), 2, "{expected:?}");
                assert_eq!(found, "1 , 2");
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_fragment_specifier_this_build_lacks_is_named_rather_than_matched_wrongly() {
        let definition = definition("macro_rules! m { ($m:stmt) => { $m } }");
        match definition.expand(TokenStream::new(), 0, &mut Vec::new()) {
            Err(Failure::Unsupported(message)) => assert!(message.contains("`stmt`"), "{message}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_metavariable_used_without_its_repetition_is_refused_not_dropped() {
        let src = "macro_rules! m { ($($x:expr),*) => { $x } }";
        assert!(matches!(expand(src, "1, 2"), Err(Failure::Unguarded(_))));
    }

    #[test]
    fn dollar_crate_is_the_crate_root_path() {
        assert_eq!(expand("macro_rules! m { () => { $crate::f() } }", "").unwrap(), "crate :: f ()");
        // `$crate` alone is the bare crate root, not a metavariable reference.
        assert_eq!(expand("macro_rules! m { () => { $crate } }", "").unwrap(), "crate");
    }

    #[test]
    fn dollar_crate_of_an_imported_definition_names_the_crate_that_wrote_it() {
        // A definition re-read from another crate's metadata expands in this crate,
        // but `$crate` still means the crate that wrote it: `::a::f()` is the path
        // this crate can spell to the same item, and the leading `::` is what keeps
        // a module named `a` at the call site from answering it.
        let file: syn::File = syn::parse_str("macro_rules! m { () => { $crate::f($crate::X) } }").expect("parses");
        let syn::Item::Macro(item) = &file.items[0] else { panic!("a macro item") };
        let imported = Definition::imported("m", Span::DUMMY, item.mac.tokens.clone(), "a");
        let out = imported.expand(TokenStream::new(), 0, &mut Vec::new()).expect("expands");
        assert_eq!(out.to_string(), ":: a :: f (:: a :: X)");
        // A repetition and a nested group keep it too.
        let file: syn::File = syn::parse_str("macro_rules! m { ($($t:tt)*) => { [ $($crate::g($t))* ] } }").expect("parses");
        let syn::Item::Macro(item) = &file.items[0] else { panic!("a macro item") };
        let imported = Definition::imported("m", Span::DUMMY, item.mac.tokens.clone(), "a");
        let out = imported.expand("1 2".parse().expect("tokenizes"), 0, &mut Vec::new()).expect("expands");
        assert_eq!(out.to_string(), "[:: a :: g (1) :: a :: g (2)]");
    }

    #[test]
    fn an_item_fragment_takes_a_whole_item_and_its_attributes() {
        // A `fn` is refused rather than forwarded: `strip_fn_bodies` empties every
        // function body before a macro sees its arguments, so a forwarded `fn`
        // would compile to nothing. Refusing the shape is the loud answer.
        assert!(matches!(
            expand("macro_rules! m { ($i:item) => { $i } }", "#[inline] fn f() -> u8 { 1 }"),
            Err(Failure::Unsupported(_))
        ));
        // A bodyless item — a braced `struct` with a field — is forwarded whole,
        // attributes and all.
        assert_eq!(
            expand(
                "macro_rules! m { ($i:item) => { $i } }",
                "#[repr(C)] struct S { v: i64 }",
            )
            .unwrap(),
            "# [repr (C)] struct S { v : i64 }"
        );
        // A `macro_rules!` definition is an item too, attributes and all: this is how
        // `anyhow`'s `__ensure!` carries `ensure!`'s `#[macro_export]` through.
        assert_eq!(
            expand(
                "macro_rules! m { ($i:item) => { $i } }",
                "#[macro_export] macro_rules! inner { () => { 1 } }",
            )
            .unwrap(),
            "# [macro_export] macro_rules ! inner { () => { 1 } }"
        );
        // Something that is not an item does not match `:item`.
        assert!(expand("macro_rules! m { ($i:item) => { $i } }", "1 + 2").is_err());
    }

    #[test]
    fn a_two_mark_separator_joins_the_iterations() {
        // `$($s:ident)::+` separates path segments with `::` — two marks that form one
        // separator token. `serde`'s `declare_error_trait!` writes this.
        assert_eq!(
            expand("macro_rules! m { ($($s:ident)::+) => { $($s)::+ } }", "a::b::c").unwrap(),
            "a :: b :: c"
        );
        assert!(expand("macro_rules! m { ($($s:ident)::+) => { $($s)::+ } }", "a::b,").is_err());
    }

    #[test]
    fn a_let_inside_a_group_in_a_repetition_is_each_iterations_own() {
        // Each iteration writes its own copy of the group, so a `let` inside a brace is
        // that iteration's binding — `serde`'s `array_impls!` binds `fail_idx` inside a
        // nested `impl { fn … { … } }` this way.
        let out = expand("macro_rules! m { ($($n:tt)+) => { $( fn f() { let x = 1; $n; } )+ } }", "a b")
            .expect("a let inside a group is per-iteration");
        assert!(out.contains("let x__"), "{out}");
        // A `let` at the repetition's direct level would need one name across
        // iterations, so it is still refused.
        assert!(matches!(
            expand("macro_rules! m { ($($n:tt)+) => { $( let x = 1; )+ } }", "a b"),
            Err(Failure::Unsupported(_))
        ));
    }

    #[test]
    fn a_meta_fragment_takes_an_attribute_body() {
        // `serde`'s `forwarded_impl!` takes `$(#[$attr:meta])*` and writes the
        // attributes back: `:meta` is the contents inside `#[ … ]`.
        assert_eq!(
            expand(
                "macro_rules! m { ($(#[$a:meta])* fn f() {}) => { $(#[$a])* fn g() {} } }",
                "#[cfg(unix)] #[inline] fn f() {}",
            )
            .unwrap(),
            "# [cfg (unix)] # [inline] fn g () { }"
        );
    }

    #[test]
    fn a_tt_matches_a_lifetime_as_one_token_tree() {
        // `implement_copy_clone!($ty:ident $(<$lifetime:tt>)*)` takes `<'de>`: the
        // lifetime is one `:tt` even though it is written `'` and `de`.
        let out = expand(
            "macro_rules! m { ($ty:ident $(<$lt:tt>)*) => { impl<$($lt,)* E> Copy for $ty<$($lt,)* E> {} } }",
            "StrDeserializer<'de>",
        )
        .expect("a lifetime is one tt");
        assert_eq!(out, "impl <'de , E > Copy for StrDeserializer <'de , E > { }");
        // No generic argument still matches the zero-iteration repetition.
        assert_eq!(
            expand("macro_rules! m { ($ty:ident $(<$lt:tt>)*) => { $ty $(<$lt>)* } }", "Unit").unwrap(),
            "Unit"
        );
    }

    #[test]
    fn an_ident_before_a_brace_is_a_field_list_not_an_ambiguous_block() {
        // `$name { value, marker }` is a struct literal's field list: an ident cannot
        // take a block, so `value` is the shorthand `value: value` and only its value
        // renames. `serde`'s `primitive_deserializer!` writes this shape.
        let out = expand(
            "macro_rules! m { ($name:ident) => { fn new(value: i64) -> Self { $name { value, marker: 1 } } } }",
            "S",
        )
        .expect("an ident before a brace decides the field list");
        assert!(out.contains("S {"), "{out}");
        assert!(out.contains("marker"), "{out}");
        // The bound `value` is renamed, so the shorthand is written out as a field.
        assert!(out.contains("value :") || out.contains("value:"), "{out}");
    }

    #[test]
    fn a_nested_macro_definition_keeps_its_own_metavariables_literal() {
        // `$expr` here belongs to the inner `tri!`, not to `m!`. It must survive the
        // outer expansion verbatim so the inner definition can bind it later.
        let out = expand(
            "macro_rules! m { () => { macro_rules! tri { ($e:expr) => { $e } } } }",
            "",
        )
        .unwrap();
        assert_eq!(out, "macro_rules ! tri { ($ e : expr) => { $ e } }", "{out}");
    }
}

