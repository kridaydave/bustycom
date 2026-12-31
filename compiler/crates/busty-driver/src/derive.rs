//! The builtin derives: the registry, and the impl each one writes from a type's
//! own shape.
//!
//! rustc's `#[derive(Clone)]` is not magic: it is a compiler-known expansion that
//! writes an `impl` for the type from its fields and variants. This build has no
//! proc-macro crate to consult for the nine derives every published crate leans
//! on, so they are written here — as **Rust source**, the same way the `core::fmt`
//! floor is written, and handed to the same parser and the same pipeline as any
//! other item. That is what makes them ordinary: coherence, method resolution,
//! instantiation and code generation see an `impl` and nothing else.
//!
//! Two rules decide what a derive may say:
//!
//! - **A field is operated on the way rustc's expansion operates on it**, in
//!   declaration order — so `Ord` compares the second field only when the first
//!   is equal, and `Debug` writes `S { a: 1, b: "x" }`, `S(1)` and `S` as rustc
//!   does. A container field (`Vec<T>`, `Option<T>`, `Box<T>`, `[T; N]`) is
//!   walked *element by element*, because a copy of a vector's three words under
//!   a `clone` would be two owners of one buffer, and rustc's expansion clones
//!   the elements; the element's own trait impl is what runs, so a `Vec<T>` whose
//!   `T` does not implement the trait is rustc's `E0277` rather than a claim.
//! - **A shape this build cannot honour is refused by name**, with the code rustc
//!   uses when rustc refuses it too (`E0204` for a field that is not `Copy`,
//!   `E0277` for one that is not `Eq`) and `BUSTY002` when rustc would accept the
//!   program and this build will not generate an impl it cannot compile. A
//!   plausible-looking wrong impl is the one outcome neither rule allows.
//!
//! What is *not* here is reported by [`registry`], so the refusal a crate meets
//! names the derive and the reason rather than the absence of a proc-macro crate.

use busty_diag::Code;
use busty_syntax::{ArrayLen, BoundTree, Derive, EnumTree, FieldTree, FieldsStyle, GenericsTree, StructTree, TySrc, VariantTree, WhereTarget};

/// One derive this compiler generates itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Builtin {
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Debug,
    Default,
    Hash,
}

impl Builtin {
    /// The name the source wrote.
    pub fn name(self) -> &'static str {
        match self {
            Builtin::Clone => "Clone",
            Builtin::Copy => "Copy",
            Builtin::PartialEq => "PartialEq",
            Builtin::Eq => "Eq",
            Builtin::PartialOrd => "PartialOrd",
            Builtin::Ord => "Ord",
            Builtin::Debug => "Debug",
            Builtin::Default => "Default",
            Builtin::Hash => "Hash",
        }
    }
}

/// What the registry says about one derive name.
pub enum Registered {
    /// A derive this compiler writes from the type's shape.
    Builtin(Builtin),
    /// Not a builtin name: it names a derive a proc-macro crate may declare.
    Foreign,
}

/// The registry. Every name is answered — a derive is either written here, or
/// refused with a reason, or handed to the proc-macro path on purpose.
pub fn registry(name: &str) -> Registered {
    match name {
        "Clone" => Registered::Builtin(Builtin::Clone),
        "Copy" => Registered::Builtin(Builtin::Copy),
        "PartialEq" => Registered::Builtin(Builtin::PartialEq),
        "Eq" => Registered::Builtin(Builtin::Eq),
        "PartialOrd" => Registered::Builtin(Builtin::PartialOrd),
        "Ord" => Registered::Builtin(Builtin::Ord),
        "Debug" => Registered::Builtin(Builtin::Debug),
        "Default" => Registered::Builtin(Builtin::Default),
        "Hash" => Registered::Builtin(Builtin::Hash),
        _ => Registered::Foreign,
    }
}

/// The type a derive is written for: a struct or an enum, with the shape the
/// parser already read out of it.
pub enum Shape<'a> {
    Struct(&'a StructTree),
    Enum(&'a EnumTree),
    /// A union. Its fields are a struct's, but it has no literal that names every
    /// field, so `Clone` is a copy of the bytes and every other derive that would
    /// have to read a field is refused by name.
    Union(&'a StructTree),
}

impl Shape<'_> {
    fn name(&self) -> &str {
        match self {
            Shape::Struct(structure) | Shape::Union(structure) => &structure.name,
            Shape::Enum(enumeration) => &enumeration.name,
        }
    }

    fn generics(&self) -> &GenericsTree {
        match self {
            Shape::Struct(structure) | Shape::Union(structure) => &structure.generics,
            Shape::Enum(enumeration) => &enumeration.generics,
        }
    }

}

/// One reason a derive cannot be written: the code, and the sentence.
pub struct Refusal {
    pub code: Code,
    pub message: String,
}

impl Refusal {
    fn new(code: Code, message: impl Into<String>) -> Refusal {
        Refusal { code, message: message.into() }
    }

    /// A shape rustc compiles and this build will not: the derivation is refused
    /// rather than written into an impl that does not mean what the name says.
    fn not_built(message: impl Into<String>) -> Refusal {
        Refusal::new(Code::UNSUPPORTED, message)
    }
}

/// The source of every impl `derives` writes for `shape`, or the first refusal.
///
/// The derives are read in the order the source wrote them, because one may
/// depend on another: `Copy` is only meaningsful beside `Clone`, and rustc's own
/// refusal for the pair names the missing one.
pub fn expand(shape: &Shape, derives: &[Derive]) -> Result<String, (Builtin, Refusal)> {
    let requested: Vec<Builtin> = derives
        .iter()
        .filter_map(|derive| match registry(&derive.name) {
            Registered::Builtin(builtin) => Some(builtin),
            _ => None,
        })
        .collect();
    // The one obligation the derives carry between them that this build can see
    // from the derive list alone: `Copy` promises `Clone`, and a `#[derive(Copy)]`
    // that writes no `Clone` beside it has no promise to lean on. The comparison
    // traits' promises are not decided here — `Eq` is `PartialEq` behind a
    // totality claim, `Ord` is `Eq` and `PartialOrd` — because rustc asks them as
    // obligations on the *impl*, which a hand-written `impl PartialEq` answers
    // exactly as a derived one does. They are declared among the shipped traits
    // and checked over the whole crate, after every impl exists.
    for builtin in &requested {
        match builtin {
            Builtin::Copy if !requested.contains(&Builtin::Clone) => {
                return Err((Builtin::Copy, Refusal::new(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    format!(
                        "the trait bound `{}: Clone` is not satisfied: `Copy` requires `Clone`, and this `#[derive(Copy)]` does not derive it",
                        shape.name()
                    ),
                )));
            }
            _ => {}
        }
    }
    // A union has no literal that names every field, so the derives that would
    // have to read one — `Debug` prints the fields, `PartialEq` compares them,
    // `Default` builds them — are refused by name rather than written into an
    // impl that reads a field nobody promised is live. `Copy` is a marker and
    // `Clone` is a copy of the bytes, which is what rustc's own expansion of the
    // pair is for a union.
    if matches!(shape, Shape::Union(_)) {
        for builtin in &requested {
            if !matches!(builtin, Builtin::Clone | Builtin::Copy) {
                return Err((*builtin, Refusal::not_built(format!(
                    "a `#[derive({})]` on a union: this build writes `Clone` and `Copy` for a union, and every other derive would have to read a field nobody promised is live",
                    builtin.name()
                ))));
            }
        }
    }
    let key = order_key(shape, &requested);
    let markers = key_markers(shape, &requested);
    let mut source = String::new();
    for builtin in requested {
        // One impl per derive name, in the order the source wrote them: a
        // repeated name is rustc's E0119 and will be refused by coherence when the
        // twice-written impl lands, so nothing is dropped here.
        let written = match builtin {
            Builtin::Clone => clone_impl(shape),
            Builtin::Copy => copy_impl(shape),
            Builtin::PartialEq => partial_eq_impl(shape),
            Builtin::Eq => eq_impl(shape),
            Builtin::PartialOrd => partial_ord_impl(shape),
            Builtin::Ord => ord_impl(shape),
            Builtin::Debug => debug_impl(shape),
            Builtin::Default => default_impl(shape),
            Builtin::Hash => hash_impl(shape),
        }
        .map_err(|refusal| (builtin, refusal))?;
        source.push_str(&written);
    }
    source.push_str(&key);
    source.push_str(&markers);
    Ok(source)
}

/// `impl S { fn busty_key_cmp(&self, other: &S) -> i64 }` — `-1`, `0` or `1` —
/// when the source asked for the three derives it is written from: the order is
/// `PartialOrd`'s and `PartialEq`'s, and a type that derives one without the
/// other has no order to lend a table.
///
/// A generic type writes none: the impl's parameters would have to carry bounds
/// this shim does not name, and a table keyed by `Wrap<T>` is refused by name
/// instead.
fn order_key(shape: &Shape, requested: &[Builtin]) -> String {
    let ordered = requested.contains(&Builtin::Ord)
        && requested.contains(&Builtin::PartialOrd)
        && requested.contains(&Builtin::PartialEq);
    if !ordered || !shape.generics().params.is_empty() {
        return String::new();
    }
    let name = shape.name();
    let key = busty_store::KEY_CMP;
    format!(
        "impl {name} {{\n    fn {key}(&self, other: &{name}) -> i64 {{\n        if self < other {{ -1 }} else {{ if self == other {{ 0 }} else {{ 1 }} }}\n    }}\n}}\n"
    )
}

/// The markers a hash table reads a key's equality and hash by: one method each,
/// written only when the source derived the trait they name.
///
/// A table compares a key's bytes, and those bytes are its value only when the
/// type derived the `PartialEq` and `Hash` the comparison stands in for — so the
/// derivation itself is what the marker records. A hand-written `Eq` that compares
/// fewer fields than the struct holds writes no marker on purpose: its equality is
/// not the bytes', and admitting it would be a table that misses its own entries.
fn key_markers(shape: &Shape, requested: &[Builtin]) -> String {
    if !shape.generics().params.is_empty() {
        return String::new();
    }
    let name = shape.name();
    let mut methods = String::new();
    if requested.contains(&Builtin::PartialEq) && requested.contains(&Builtin::Eq) {
        methods.push_str(&format!("    fn {}(&self) -> i64 {{ 1 }}\n", busty_store::KEY_EQ));
    }
    if requested.contains(&Builtin::Hash) {
        methods.push_str(&format!("    fn {}(&self) -> i64 {{ 1 }}\n", busty_store::KEY_HASH));
    }
    match methods.is_empty() {
        true => String::new(),
        false => format!("impl {name} {{\n{methods}}}\n"),
    }
}

/// The impl header's generic parameters, and the type written after `for`.
///
/// rustc's derive writes the type's own parameters on the impl, each carrying
/// the derived trait as its bound — `impl<T: Clone> Clone for Wrap<T>` — and
/// the field walk then operates on a `T` through that bound, exactly as a
/// hand-written generic impl would. Lifetimes are erased by the front end, so
/// they never appear here; a const parameter is written back with the type it
/// declared (`usize` when none was read). The bound is the trait being
/// derived, for every type parameter, which is the obligation rustc's own
/// expansion writes.
///
/// The type's **own** bounds and `where` clause are written back beside it: an
/// impl header is checked for well-formedness against the type it is for, and
/// `impl<T: Clone> Clone for Adapter<T>` over `struct Adapter<T: Frag>` is
/// `E0277 T: Frag is not satisfied` — rustc's derive copies the declaration's
/// bounds onto the impl (`impl<T: Frag + Clone> Clone for Adapter<T>`) and
/// `quote`'s `IdentFragmentAdapter<T: IdentFragment>` (`runtime.rs:468`) is
/// exactly that shape.
fn generics_of(shape: &Shape, trait_name: &str) -> Result<(String, String), Refusal> {
    let generics = shape.generics();
    if let Some(text) = &generics.unsupported {
        return Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on a type with {text}: this build refuses the type itself by name"
        )));
    }
    let clause = where_clause_spelling(generics)?;
    if generics.params.is_empty() {
        return Ok((String::new(), format!("{}{}", shape.name(), clause)));
    }
    let mut written: Vec<String> = Vec::with_capacity(generics.params.len());
    let mut args: Vec<String> = Vec::with_capacity(generics.params.len());
    for param in &generics.params {
        if param.is_const {
            let const_ty = param.const_ty.as_ref().map(|ty| ty.spelling()).unwrap_or_else(|| "usize".to_owned());
            written.push(format!("const {}: {const_ty}", param.name));
        } else {
            let mut bounds: Vec<String> = Vec::with_capacity(param.bounds.len() + 1);
            for bound in &param.bounds {
                if let Some(text) = bound_spelling(bound, &param.name)? {
                    bounds.push(text);
                }
            }
            bounds.push(trait_name.to_owned());
            written.push(format!("{}: {}", param.name, bounds.join(" + ")));
        }
        args.push(param.name.clone());
    }
    let args = format!("<{}>", args.join(", "));
    Ok((format!("<{}>", written.join(", ")), format!("{}{}{}", shape.name(), args, clause)))
}

/// One bound as the impl header writes it back, or `None` for a bound that is
/// dropped.
///
/// A lifetime bound (`T: 'a`) answers `None`: the front end erases lifetimes, so it
/// constrains nothing here and writing it back would name a lifetime the impl never
/// declared. Every other shape is written as source wrote it.
fn bound_spelling(bound: &BoundTree, owner: &str) -> Result<Option<String>, Refusal> {
    let args = |args: &[TySrc]| {
        let written: Vec<String> = args.iter().map(|arg| arg.spelling()).collect();
        format!("<{}>", written.join(", "))
    };
    Ok(Some(match bound {
        BoundTree::Trait(name) => name.clone(),
        BoundTree::Static => "'static".to_owned(),
        BoundTree::Lifetime(_) => return Ok(None),
        BoundTree::Maybe(name) => format!("?{name}"),
        BoundTree::Applied { name, args: written, .. } => format!("{name}{}", args(written)),
        BoundTree::Assoc { name, bindings } => {
            let written: Vec<String> = bindings.iter().map(|(key, ty)| format!("{key} = {}", ty.spelling())).collect();
            format!("{name}<{}>", written.join(", "))
        }
        BoundTree::HigherRanked { name, args: written, .. } => format!("{name}{}", args(written)),
        BoundTree::Call { name, params, ret } => {
            let written: Vec<String> = params.iter().map(|param| param.spelling()).collect();
            format!("{name}({}) -> {}", written.join(", "), ret.spelling())
        }
        BoundTree::Unsupported(text) => {
            return Err(Refusal::not_built(format!(
                "a `#[derive(…)]` on a type whose parameter `{owner}` carries {text}: this build does not read that bound, and an impl written without it would not be the one the type declares"
            )));
        }
    }))
}

/// The declaration's `where` clause written back onto the impl, empty when it has
/// none. A predicate naming a bound this build does not read is refused rather than
/// written back short, for the same reason a parameter's bound is.
fn where_clause_spelling(generics: &GenericsTree) -> Result<String, Refusal> {
    if generics.where_preds.is_empty() {
        return Ok(String::new());
    }
    let mut preds: Vec<String> = Vec::with_capacity(generics.where_preds.len());
    for pred in &generics.where_preds {
        let target = match &pred.target {
            WhereTarget::Param(name) => name.clone(),
            WhereTarget::SelfType => "Self".to_owned(),
            WhereTarget::Other(text) => text.clone(),
        };
        let mut bounds: Vec<String> = Vec::with_capacity(pred.bounds.len());
        for bound in &pred.bounds {
            if let Some(text) = bound_spelling(bound, &target)? {
                bounds.push(text);
            }
        }
        if !bounds.is_empty() {
            preds.push(format!("{target}: {}", bounds.join(" + ")));
        }
    }
    match preds.is_empty() {
        true => Ok(String::new()),
        false => Ok(format!(" where {}", preds.join(", "))),
    }
}

/// One field of a struct or variant, as a place on `self` or on `other`.
fn place(receiver: &str, field: &FieldTree) -> String {
    match &field.name {
        Some(name) => format!("{receiver}.{name}"),
        None => format!("{receiver}.{}", field.index),
    }
}

/// Whether a value of this type is copied by reading it, which is what makes a
/// field operate without a method call.
fn copied(ty: &TySrc) -> bool {
    match ty {
        TySrc::Unit | TySrc::Int(_) | TySrc::Float(_) | TySrc::Bool | TySrc::Char => true,
        TySrc::Str => true,
        TySrc::Ref { mutable: false, .. } => true,
        TySrc::Slice { mutable: false, bare: false, .. } => true,
        TySrc::Ptr { .. } => true,
        TySrc::Fn { .. } => true,
        TySrc::Array { elem, .. } => copied(elem),
        // A tuple is copied when each of its elements is, which is rustc's
        // builtin `Copy` for tuples.
        TySrc::Tuple(elements) => elements.iter().all(copied),
        // `Option<T>` copies when its payload does — this build's own `is_copy`
        // answers an `Option` as its element's answer — which is what decides how a
        // variant's payload binds: an `Option<&T>` field binds by value, so a walk
        // over it reads the bind itself and not the place behind it.
        TySrc::App { name, args } if name == "Option" && args.len() == 1 => copied(&args[0]),
        _ => false,
    }
}

/// Whether the written type is this build's `String`, under any of the paths a
/// crate spells it with.
fn is_string(ty: &TySrc) -> bool {
    match ty {
        TySrc::Named(name) => name == "String",
        TySrc::Path(segments) => segments.last().is_some_and(|segment| segment == "String"),
        _ => false,
    }
}

/// Whether the written type is `Vec<…>`, this build's heap vector.
fn is_vec(ty: &TySrc) -> bool {
    matches!(ty, TySrc::App { name, .. } if name == "Vec")
        || matches!(ty, TySrc::Path(segments) if segments.last().is_some_and(|segment| segment == "Vec"))
}

/// A field whose type holds other values, which is what a derive steps *into*
/// rather than operating on as a leaf: `Vec<T>`, `Option<T>`, `Box<T>` and
/// `[T; N]`. rustc's expansion operates on each element of one, so the derives
/// here do the same — an element's own `clone`, `{:?}`, `==`, `hash` or order,
/// never a copy of the container's words.
enum Container<'a> {
    Vec(&'a TySrc),
    Option(&'a TySrc),
    Boxed(&'a TySrc),
    Array(&'a TySrc, u64),
}

impl<'a> Container<'a> {
    fn inner(&self) -> &'a TySrc {
        match self {
            Container::Vec(inner) | Container::Option(inner) | Container::Boxed(inner) | Container::Array(inner, _) => inner,
        }
    }
}

/// The container a written type is, when it is one.
fn container_of(ty: &TySrc) -> Option<Container<'_>> {
    match ty {
        TySrc::App { name, args } => match (name.as_str(), args.as_slice()) {
            ("Vec", [inner]) => Some(Container::Vec(inner)),
            ("Option", [inner]) => Some(Container::Option(inner)),
            ("Box", [inner]) => Some(Container::Boxed(inner)),
            _ => None,
        },
        // A length this build can only name through an associated const is not a
        // number a derive can walk to.
        TySrc::Array { elem, len: ArrayLen::Lit(len) } => Some(Container::Array(elem, *len)),
        TySrc::Array { .. } => None,
        _ => None,
    }
}

/// The expression a comparison, an order or a hash reads a variant payload as.
///
/// A payload is bound by reference out of `match self` (`String` and every
/// container included), so the binding is `&payload` and the walk's own
/// statements want the payload: `(*v0)` is the place it was matched out of, read
/// where it lies. Comparing the binding instead would compare two references —
/// which the operator answers for `==` and a hash method answers by forwarding,
/// but not for `<` on a borrowed `String`, and never by walking a container's
/// elements. A payload this build binds by value (`&str`, a slice) is already the
/// value the walk read.
fn payload_place(ty: &TySrc, bind: &str) -> String {
    match payload_binds_by_reference(ty) {
        true => format!("(*{bind})"),
        false => bind.to_owned(),
    }
}

/// The names a derive's own statements bind, so two containers in one body do
/// not shadow each other's loop or binding.
#[derive(Default)]
struct Names(usize);

impl Names {
    fn next(&mut self, prefix: &str) -> String {
        let name = format!("__{prefix}{}", self.0);
        self.0 += 1;
        name
    }
}

/// A field's type as a diagnostic names it: the source's own spelling, quoted,
/// without the "the type" the long form carries.
fn describe(ty: &TySrc) -> String {
    ty.describe().replace("the type ", "")
}

fn struct_fields<'a>(shape: &'a Shape<'_>) -> Vec<&'a FieldTree> {
    match shape {
        Shape::Struct(structure) | Shape::Union(structure) => structure.fields.iter().collect(),
        Shape::Enum(_) => Vec::new(),
    }
}

/// A struct's literal, with one expression per field in declaration order.
fn struct_literal(shape: &Shape, exprs: &[String]) -> Result<String, Refusal> {
    let Shape::Struct(structure) = shape else { return Err(Refusal::not_built("an enum as a struct literal")) };
    Ok(match structure.style {
        FieldsStyle::Unit => structure.name.clone(),
        FieldsStyle::Tuple => format!("{}({})", structure.name, exprs.join(", ")),
        FieldsStyle::Named => {
            let written: Vec<String> = structure
                .fields
                .iter()
                .zip(exprs)
                .map(|(field, expr)| format!("{}: {expr}", field.describe()))
                .collect();
            format!("{} {{ {} }}", structure.name, written.join(", "))
        }
    })
}

/// One expression per field of a struct, from a builder that may refuse.
fn map_fields<F>(shape: &Shape, mut one: F) -> Result<Vec<String>, Refusal>
where
    F: FnMut(&FieldTree) -> Result<String, Refusal>,
{
    struct_fields(shape).iter().map(|field| one(field)).collect()
}

/// `impl Clone for S { fn clone(&self) -> S { … } }`: every field cloned in
/// declaration order, and a `String` cloned by the bytes of its buffer rather
/// than by a method this build does not carry on it.
///
/// A container field is cloned **element by element**, which is what rustc's
/// expansion does: a vector through its own `iter`, an `Option` through a `match`
/// that stays `None`, a `Box` through its pointee, an array by naming each
/// element. The inner type's own `clone` is what runs, so a `Vec<T>` whose `T` is
/// not `Clone` is a refusal (`E0277`) rather than a copy of the vector's words.
fn clone_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Clone")?;
    if let Shape::Enum(enumeration) = shape {
        return clone_enum(enumeration, &generics, &self_ty);
    }
    // A union cannot be built field by field — one field is live and nothing says
    // which — so a clone is the value itself, which is a copy and so needs the
    // type to be `Copy`, exactly the obligation rustc's own expansion of
    // `#[derive(Clone)]` on a union carries.
    if let Shape::Union(_) = shape {
        return Ok(format!(
            "impl{generics} Clone for {self_ty} {{\n    fn clone(&self) -> {self_ty} {{\n        *self\n    }}\n}}\n"
        ));
    }
    let exprs = map_fields(shape, |field| clone_value(shape.name(), &field.ty, &place("self", field)))?;
    let body = struct_literal(shape, &exprs)?;
    Ok(format!(
        "impl{generics} Clone for {self_ty} {{\n    fn clone(&self) -> {self_ty} {{\n        {body}\n    }}\n}}\n"
    ))
}

/// One field's clone, as the expression that is its value.
fn clone_value(holder: &str, ty: &TySrc, place: &str) -> Result<String, Refusal> {
    if copied(ty) {
        return Ok(place.to_owned());
    }
    if is_string(ty) {
        return Ok(format!("String::from({place}.as_str())"));
    }
    if let Some(container) = container_of(ty) {
        let inner = container.inner();
        return Ok(match container {
            // The chain's item is the reference `iter()` hands, so an element this
            // build copies is taken out of it by `cloned` and one it does not is
            // cloned through its own impl.
            // A text element is cloned into a new buffer element by element: the
            // chain's item would be a `String` read out of a borrowed sequence,
            // which this build refuses, so the copy is the index walk a `push`
            // of each element's view.
            Container::Vec(_) if is_string(inner) => format!(
                "{{ let mut __c: Vec<String> = Vec::new(); let mut __i: usize = 0; while __i < {place}.len() {{ let __e = &{place}[__i]; __c.push(String::from(__e.as_str())); __i = __i + 1; }} __c }}"
            ),
            // `iter()`'s item is a reference now, so an element this build copies
            // is taken out of it by `cloned` — rustc's `map(|v| v.clone())` written
            // the way this build spells it.
            Container::Vec(_) if copied(inner) => format!("{place}.iter().cloned().collect()"),
            Container::Vec(_) => format!("{place}.iter().map(|v| {}).collect()", clone_element(holder, inner, "v")?),
            // `match __r` binds the payload by reference out of `&Option<T>`, so an
            // element this build copies is read through that borrow: `Some(*v)` —
            // unless it is a payload with no reference here, which stays the copy.
            Container::Option(_) => format!(
                "{{ let __r = &{place}; match __r {{ Some(v) => Some({}), None => None }} }}",
                match copied(inner) {
                    true => match payload_binds_by_reference(inner) {
                        true => "(*v)".to_owned(),
                        false => "v".to_owned(),
                    },
                    false => clone_element(holder, inner, "v")?,
                }
            ),
            // `Box<str>`: the box owns a block of text, so its clone is a new block
            // holding a copy — rustc's `impl<T: ?Sized + Clone> Clone for Box<T>`
            // reaches `str`'s own clone the same way. `Box::new` would name a
            // `Box<&str>`, which is not the field's type: the two-word box is the
            // string's, so the copy is the boxed-string constructor.
            Container::Boxed(_) if matches!(inner, TySrc::Str) => format!("Box::from(*{place})"),
            // `Box<[T]>`: the box owns a block of elements, so its clone is a new
            // block holding a copy of them. `Box::new` would name a `Box<Box<[T]>>`
            // and the pointee is an unsized value with no read of its own, so the
            // copy is the boxed slice's constructor over a view of what the box
            // holds.
            Container::Boxed(_) if matches!(inner, TySrc::Slice { .. }) => format!("Box::from(&{place}[..])"),
            Container::Boxed(_) => format!("Box::new({})", clone_value(holder, inner, &format!("(*{place})"))?),
            Container::Array(_, len) => {
                // A text element is borrowed into a local before its view is
                // taken: `as_str` on an element read out of an index is refused by
                // name, and the borrow is the place the view is of. An element that
                // is itself a container is borrowed for the same reason and one of
                // its own: the clone of a container is an expression over a place,
                // and reading the slot by value would move an array that is not
                // `Copy` out of the field (`[Vec<i64>; 2]`).
                let mut lets = String::new();
                let mut values = Vec::new();
                for index in 0..len {
                    let element = format!("{place}[{index}]");
                    if is_string(inner) {
                        lets.push_str(&format!("let __e{index} = &{element}; "));
                        values.push(format!("String::from(__e{index}.as_str())"));
                    } else if container_of(inner).is_some() {
                        lets.push_str(&format!("let __e{index} = &{element}; "));
                        values.push(clone_element(holder, inner, &format!("__e{index}"))?);
                    } else {
                        values.push(clone_element(holder, inner, &element)?);
                    }
                }
                match lets.is_empty() {
                    true => format!("[{}]", values.join(", ")),
                    false => format!("{{ {lets}[{}] }}", values.join(", ")),
                }
            }
        });
    }
    match ty {
        // `&mut T` is the one reference that is not `Clone` — two `&mut` to one
        // place is the aliasing the marker exists to keep — so rustc's own E0277
        // names it rather than a copy of the pointer.
        TySrc::Ref { mutable: true, of } => Err(Refusal::new(
            Code::TRAIT_NOT_IMPLEMENTED,
            format!(
                "the trait bound `&mut {}: Clone` is not satisfied: a `&mut` reference is not `Clone`, and `#[derive(Clone)]` on `{}` clones field `{}`",
                describe(of),
                holder,
                place
            ),
        )),
        TySrc::Unsupported(text) => Err(Refusal::not_built(format!("a `#[derive(Clone)]` on a field of type {text}"))),
        // A field whose clone is a method call there is nothing to resolve:
        // refused by name where the derive is written, rather than written as an
        // impl that fails at the call site.
        _ => Ok(format!("{place}.clone()")),
    }
}

/// One element's clone, inside a container's walk.
///
/// An element that is itself a container is cloned the same way the field was:
/// the walk does not stop at one level, it steps into the element's own shape
/// with the element as the place. rustc's expansion is recursive for the same
/// reason — its `clone` of a `Vec<Option<T>>` calls the element's `Clone`, and
/// the element's own expansion is the nested walk. The element arrives as a
/// reference (`v` in a `map`, the binding of an `Option`'s `match`), so the
/// place the nested walk reads is its pointee.
fn clone_element(holder: &str, ty: &TySrc, place: &str) -> Result<String, Refusal> {
    if copied(ty) {
        return Ok(place.to_owned());
    }
    if is_string(ty) {
        return Ok(format!("String::from({place}.as_str())"));
    }
    if container_of(ty).is_some() {
        return clone_value(holder, ty, &format!("(*{place})"));
    }
    match ty {
        TySrc::Unsupported(text) => Err(Refusal::not_built(format!("a `#[derive(Clone)]` on an element of type {text}"))),
        TySrc::Ref { mutable: true, of } => Err(Refusal::new(
            Code::TRAIT_NOT_IMPLEMENTED,
            format!("the trait bound `&mut {}: Clone` is not satisfied: a `&mut` reference is not `Clone`", describe(of)),
        )),
        _ => Ok(format!("{place}.clone()")),
    }
}

/// An enum's `Clone`: a `match` over the variants, each payload cloned in place.
fn clone_enum(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut arms = Vec::new();
    for variant in &enumeration.variants {
        let mut binds = Vec::new();
        let mut exprs = Vec::new();
        for field in &variant.fields {
            binds.push(format!("v{}", field.index));
            exprs.push(clone_binding(&field.ty, &format!("v{}", field.index), variant)?);
        }
        let pattern = match variant.style {
            FieldsStyle::Unit => format!("{}::{}", enumeration.name, variant.name),
            FieldsStyle::Tuple => format!("{}::{}({})", enumeration.name, variant.name, binds.join(", ")),
            FieldsStyle::Named => format!("{}::{} {{ {} }}", enumeration.name, variant.name, variant_written(field_names(variant), &binds)),
        };
        let value = match variant.style {
            FieldsStyle::Unit => format!("{}::{}", enumeration.name, variant.name),
            FieldsStyle::Tuple => format!("{}::{}({})", enumeration.name, variant.name, exprs.join(", ")),
            FieldsStyle::Named => format!("{}::{} {{ {} }}", enumeration.name, variant.name, variant_written(field_names(variant), &exprs)),
        };
        arms.push(format!("            {pattern} => {value},"));
    }
    Ok(format!(
        "impl{generics} Clone for {self_ty} {{\n    fn clone(&self) -> {self_ty} {{\n        match self {{\n{}\n        }}\n    }}\n}}\n",
        arms.join("\n")
    ))
}

fn field_names(variant: &busty_syntax::VariantTree) -> Vec<String> {
    variant.fields.iter().map(|field| field.describe()).collect()
}

fn variant_written(names: Vec<String>, exprs: &[String]) -> String {
    names
        .iter()
        .zip(exprs)
        .map(|(name, expr)| match name.chars().next().is_some_and(|first| first.is_ascii_digit()) {
            true => expr.clone(),
            false => format!("{name}: {expr}"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Whether an enum payload binds through `&self` as a reference this build
/// carries: a named struct or enum type (the payload `AnsiColor` in anstyle's
/// `Color::Ansi` is the shape), whose own trait impl a method call on the
/// reference reaches exactly as rustc's expansion reaches it. A `String`, a
/// `Vec` and the container payloads have no one-word reference here, so a
/// derive over one keeps its refusal by name.
fn binds_through_ref(ty: &TySrc) -> bool {
    matches!(ty, TySrc::Named(_) | TySrc::Path(_) | TySrc::App { .. }) && !is_string(ty) && !is_vec(ty)
}

/// Whether a payload of this type is *bound by reference* out of `match self` —
/// the checker's default binding mode, which binds every payload through the
/// reference it was read out of except the ones this build has no reference to
/// name it with: `()`, `!`, `str` and `&str`, a slice and a trait object keep the
/// copy, and a copied payload's binding is therefore a pointer while an unsized
/// one's is the value.
fn payload_binds_by_reference(ty: &TySrc) -> bool {
    match ty {
        TySrc::Unit | TySrc::Never | TySrc::Str | TySrc::Slice { .. } | TySrc::Dyn { .. } => false,
        TySrc::Ref { of, .. } => !matches!(**of, TySrc::Str),
        _ => true,
    }
}

fn clone_binding(ty: &TySrc, bind: &str, variant: &busty_syntax::VariantTree) -> Result<String, Refusal> {
    // A payload is bound by reference out of `match self` — rustc's default
    // binding mode, copied payloads included — so a copied one is read through the
    // borrow to build the variant: `Token::Word(*v0)`. Writing the binding itself
    // asked for a `u64` and offered a `&u64`. A payload with no reference here
    // (`&str`, a slice) is still the copy it was.
    if copied(ty) {
        return Ok(match payload_binds_by_reference(ty) {
            true => format!("(*{bind})"),
            false => bind.to_owned(),
        });
    }
    // A payload that owns a buffer is cloned the way a field of the same type is:
    // the binding is `&payload`, so the text reads as its view through the borrow
    // and a container is cloned from the place behind it. rustc's expansion writes
    // the same thing — its pattern binds the payload by reference and `Clone::clone`
    // receives that reference — and the field path below already reaches every shape
    // here, which is why a `Raw(String)` variant is the same unit as `struct Raw(String)`.
    if is_string(ty) {
        return Ok(format!("String::from({bind}.as_str())"));
    }
    if container_of(ty).is_some() {
        return clone_value(&variant.name, ty, &format!("(*{bind})"));
    }
    if binds_through_ref(ty) {
        // The binding is `&payload`, and `clone` on it is the payload's own
        // `Clone` — the call rustc's expansion writes, through the reference
        // the pattern bound.
        return clone_value(&variant.name, ty, bind);
    }
    Err(Refusal::not_built(format!(
        "a `#[derive(Clone)]` on variant `{}` with a payload of type {}: this build binds a payload through a reference by copying it, so only a copied type (a number, a `bool`, a `char`, a reference or a raw pointer) can be cloned there",
        variant.name,
        describe(ty)
    )))
}

/// `impl Copy for S {}`: the marker itself, and nothing else.
///
/// The obligation is on the fields, and it is checked where the impls are: a field
/// that is not `Copy` is rustc's `E0204`, refused by the registration pass once
/// every `impl` in the crate exists — so a field whose type is *this crate's* own
/// `Copy` struct is copyable here, and a `String` field is not. A derive cannot
/// answer that question itself: it runs before any impl is registered.
fn copy_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Copy")?;
    Ok(format!("impl{generics} Copy for {self_ty} {{}}\n"))
}

/// `impl PartialEq for S { fn eq(&self, other: &S) -> bool { … } }`: every field
/// compared in declaration order, answering `false` at the first difference, and
/// for an enum the variant pair first.
fn partial_eq_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "PartialEq")?;
    let params: Vec<String> = shape.generics().params.iter().filter(|param| !param.is_const).map(|param| param.name.clone()).collect();
    if let Shape::Enum(enumeration) = shape {
        return eq_enum(enumeration, &generics, &self_ty, &params);
    }
    let mut lines = Vec::new();
    let mut names = Names::default();
    for field in struct_fields(shape) {
        eq_value(shape.name(), &field.ty, &place("self", field), &place("other", field), &mut lines, 0, &mut names, &params)?;
    }
    let body = match lines.is_empty() {
        true => "        true".to_owned(),
        false => format!("{}\n        true", lines.join("\n")),
    };
    Ok(format!(
        "impl{generics} PartialEq for {self_ty} {{\n    fn eq(&self, other: &{self_ty}) -> bool {{\n{body}\n    }}\n}}\n"
    ))
}

/// Whether a value of this type is text — a `&str` or a `String`, which every
/// text operator answers for as two byte runs.
fn is_text(ty: &TySrc) -> bool {
    matches!(ty, TySrc::Str) || is_string(ty)
}

/// The two operand expressions for one text element of a container.
///
/// A text element is borrowed into a local and read as its `&str` view: a
/// `String` read out of an index by value is a move out of the container
/// (`E0507`), and `as_str` on a read that is not a place is refused by name, so
/// the borrow is what makes the element a place the view can be taken of. The
/// view is also what a pair of texts compares and orders by — a `&String` pair is
/// not a text pair to the operator table.
///
/// Only text takes this route: every other element is handed on as it sits. A
/// named element that owns something is compared through its place by
/// `eq_value`'s leaf, and ordered as the element's own `<`.
fn element_operands(
    pad: &str,
    ty: &TySrc,
    left: &str,
    right: &str,
    lines: &mut Vec<String>,
    names: &mut Names,
) -> (String, String) {
    if !is_text(ty) {
        return (left.to_owned(), right.to_owned());
    }
    let a = names.next("t");
    let b = names.next("t");
    lines.push(format!("{pad}let {a} = &{left};"));
    lines.push(format!("{pad}let {b} = &{right};"));
    (format!("{a}.as_str()"), format!("{b}.as_str()"))
}

/// The two operand expressions for one element of a container that is itself a
/// container.
///
/// A nested element is borrowed into a row of its own before the walk steps into
/// it: `&v[i][j]` — a borrow of a place that is itself an index — is refused by
/// name here, while `&v[i]` is a borrow of an index and `&row[j]` of the row
/// local. The row is the element's own place, so the walk reads it where it lies
/// and nothing is copied out of it.
fn row_operands(
    pad: &str,
    left: &str,
    right: &str,
    index: &str,
    lines: &mut Vec<String>,
    names: &mut Names,
) -> (String, String) {
    let a = names.next("r");
    let b = names.next("r");
    lines.push(format!("{pad}let {a} = &{left}[{index}];"));
    lines.push(format!("{pad}let {b} = &{right}[{index}];"));
    (format!("(*{a})"), format!("(*{b})"))
}

/// One element of a container, borrowed the way its own shape needs: a nested
/// container through a row of its own, text through its `&str` view, and anything
/// else as the place the index names.
fn slot_operands(
    pad: &str,
    inner: &TySrc,
    left: &str,
    right: &str,
    index: &str,
    lines: &mut Vec<String>,
    names: &mut Names,
) -> (String, String) {
    if container_of(inner).is_some() {
        return row_operands(pad, left, right, index, lines, names);
    }
    element_operands(pad, inner, &format!("{left}[{index}]"), &format!("{right}[{index}]"), lines, names)
}

/// The operand expression for a payload matched through a reference: it is
/// already a place, so a text payload reads as its `&str` view directly.
fn payload_operand(ty: &TySrc, expr: &str) -> String {
    match is_text(ty) {
        true => format!("{expr}.as_str()"),
        false => expr.to_owned(),
    }
}

/// One field's comparison, as statements that answer `false` at the first
/// difference and fall through when the two values agree — rustc's `&&` over the
/// fields, with the same short circuit.
///
/// A container is walked element by element: a vector by its length and then its
/// indices, an array by its indices, an `Option` by its tag and then its payload,
/// a `Box` by its pointee. Each element is compared through its own `PartialEq`,
/// so a vector of a type with no `==` is a bound this build refuses rather than
/// an answer it invents.
fn eq_value(
    holder: &str,
    ty: &TySrc,
    left: &str,
    right: &str,
    lines: &mut Vec<String>,
    depth: usize,
    names: &mut Names,
    params: &[String],
) -> Result<(), Refusal> {
    let pad = " ".repeat(8 + depth * 4);
    if let Some(container) = container_of(ty) {
        let inner = container.inner();
        match container {
            Container::Vec(_) => {
                comparable(holder, inner, "PartialEq")?;
                let index = names.next("i");
                lines.push(format!("{pad}if {left}.len() != {right}.len() {{ return false; }}"));
                lines.push(format!("{pad}let mut {index}: usize = 0;"));
                lines.push(format!("{pad}while {index} < {left}.len() {{"));
                let inner_pad = format!("{pad}    ");
                let (element_left, element_right) =
                    slot_operands(&inner_pad, inner, left, right, &index.to_string(), lines, names);
                eq_value(holder, inner, &element_left, &element_right, lines, depth + 1, names, params)?;
                lines.push(format!("{pad}    {index} = {index} + 1;"));
                lines.push(format!("{pad}}}"));
            }
            Container::Array(_, len) => {
                comparable(holder, inner, "PartialEq")?;
                for index in 0..len {
                    let (element_left, element_right) = slot_operands(&pad, inner, left, right, &index.to_string(), lines, names);
                    eq_value(holder, inner, &element_left, &element_right, lines, depth, names, params)?;
                }
            }
            Container::Option(_) => {
                comparable(holder, inner, "PartialEq")?;
                let a = names.next("a");
                let b = names.next("b");
                // The scrutinee is a reference bound to a local, so a payload is
                // borrowed from the field rather than moved out of it. A `match`
                // on the field's own place reads it by value, which emptied the
                // field — `S { v: Some(7) }` answered `None` after its own
                // `clone` — and a payload this build will not copy out of a
                // reference (`String`, a struct) is rustc's `E0507` there.
                let left_ref = names.next("r");
                let right_ref = names.next("r");
                lines.push(format!("{pad}let {left_ref} = &{left};"));
                lines.push(format!("{pad}let {right_ref} = &{right};"));
                lines.push(format!("{pad}if {left_ref}.is_none() != {right_ref}.is_none() {{ return false; }}"));
                lines.push(format!("{pad}match {left_ref} {{"));
                lines.push(format!("{pad}    Some({a}) => match {right_ref} {{"));
                lines.push(format!("{pad}        Some({b}) => {{"));
                eq_value(holder, inner, &payload_operand(inner, &a), &payload_operand(inner, &b), lines, depth + 2, names, params)?;
                lines.push(format!("{pad}        }}"));
                lines.push(format!("{pad}        None => {{}}"));
                lines.push(format!("{pad}    }},"));
                lines.push(format!("{pad}    None => {{}}"));
                lines.push(format!("{pad}}}"));
            }
            Container::Boxed(_) => {
                eq_value(holder, inner, &format!("(*{left})"), &format!("(*{right})"), lines, depth, names, params)?;
            }
        }
        return Ok(());
    }
    comparable(holder, ty, "PartialEq")?;
    match ty {
        // A reference to a named type compares as the reference: `(*left)` would
        // be a value read through a reference, refused by name in this build,
        // while `left == right` on two `&A` is `A`'s own `PartialEq` forwarded —
        // rustc's `PartialEq for &A`, and the comparison the pattern bindings
        // of an enum payload already make.
        TySrc::Ref { of, .. } if binds_through_ref(of) => {
            lines.push(format!("{pad}if {left} != {right} {{ return false; }}"));
            Ok(())
        }
        TySrc::Ref { of, .. } if !matches!(**of, TySrc::Str) => {
            eq_value(holder, of, &format!("(*{left})"), &format!("(*{right})"), lines, depth, names, params)
        }
        // A named type's value is compared through its place, not out of it:
        // `self.items[i]` is behind `&self`, and an element that owns a buffer
        // cannot be read out of an index at all (`E0507`), while `&a != &b` is the
        // element's own `PartialEq` forwarded — the same shape the reference arm
        // above writes. A scalar, a reference and a type parameter keep the direct
        // spelling: a parameter's `==` is its bound's, and a borrow of it is not the
        // same comparison.
        TySrc::Named(_) if !is_text(ty) => {
            lines.push(format!("{pad}if &({left}) != &({right}) {{ return false; }}"));
            Ok(())
        }
        TySrc::Path(_) if !is_text(ty) => {
            lines.push(format!("{pad}if &({left}) != &({right}) {{ return false; }}"));
            Ok(())
        }
        // A text comparison is a comparison of two views: `&a != &b` on a pair of
        // `&str` views borrows a temporary, and a `&String` pair is not a text
        // pair to the operator table — while the views themselves are.
        _ => {
            lines.push(format!("{pad}if {left} != {right} {{ return false; }}"));
            Ok(())
        }
    }
}

/// Whether `==` on this field's type is an answer this build computes. A
/// comparison it does not compute would be a compile error inside the impl, so the
/// derive refuses the field first, naming it.
///
/// A `String` is compared by its text: `a == b` on two of them is the byte walk
/// rustc's `PartialEq for String` is, so an owning field of one is a comparison
/// this build has — the one it refused by name until a derive over a `String`
/// field could write it.
fn comparable(holder: &str, ty: &TySrc, trait_name: &str) -> Result<(), Refusal> {
    match ty {
        TySrc::Unsupported(text) => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{holder}` with a field of type {text}"
        ))),
        _ => Ok(()),
    }
}

fn eq_enum(enumeration: &EnumTree, generics: &str, self_ty: &str, params: &[String]) -> Result<String, Refusal> {
    let mut arms = Vec::new();
    let mut names = Names::default();
    for variant in &enumeration.variants {
        let mut left = Vec::new();
        let mut right = Vec::new();
        for field in &variant.fields {
            left.push(format!("a{}", field.index));
            right.push(format!("b{}", field.index));
        }
        let pattern = variant_pattern(&enumeration.name, variant, &left);
        // A payload is compared by the same walk a field of its type is: the
        // payload bound by reference is read where it lies, so a `String` or a
        // container of them compares without a copy, and a payload that is itself
        // a container is stepped into rather than refused.
        let mut lines = Vec::new();
        for field in &variant.fields {
            eq_value(
                &enumeration.name,
                &field.ty,
                &payload_place(&field.ty, &format!("a{}", field.index)),
                &payload_place(&field.ty, &format!("b{}", field.index)),
                &mut lines,
                3,
                &mut names,
                params,
            )?;
        }
        let equality = match lines.is_empty() {
            true => "true".to_owned(),
            false => format!("{{\n{}\n                    true\n                }}", lines.join("\n")),
        };
        arms.push(format!(
            "            {pattern} => match other {{\n                {} => {equality},\n                _ => false,\n            }},",
            variant_pattern(&enumeration.name, variant, &right)
        ));
    }
    Ok(format!(
        "impl{generics} PartialEq for {self_ty} {{\n    fn eq(&self, other: &{self_ty}) -> bool {{\n        match self {{\n{}\n        }}\n    }}\n}}\n",
        arms.join("\n")
    ))
}

fn variant_pattern(type_name: &str, variant: &busty_syntax::VariantTree, binds: &[String]) -> String {
    match variant.style {
        FieldsStyle::Unit => format!("{type_name}::{}", variant.name),
        FieldsStyle::Tuple => format!("{type_name}::{}({})", variant.name, binds.join(", ")),
        FieldsStyle::Named => format!("{type_name}::{} {{ {} }}", variant.name, variant_written(field_names(variant), binds)),
    }
}

/// `impl Eq for S {}`: a marker whose obligation is that every field is `Eq`. A
/// float is the one field that is not, which is rustc's own `E0277` — and a
/// container of one is the same obligation, since `Vec<f64>` is `Eq` only when
/// `f64` is.
fn eq_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Eq")?;
    let check = |field: &FieldTree| -> Result<(), Refusal> {
        eq_element_of(shape.name(), &field.ty, &field.describe(), "field")
    };
    match shape {
        Shape::Struct(_) => {
            for field in struct_fields(shape) {
                check(field)?;
            }
        }
        Shape::Enum(enumeration) => {
            for variant in &enumeration.variants {
                for field in &variant.fields {
                    check(field)?;
                }
            }
        }
        // `expand` refuses this derive on a union before any impl is written; the
        // arm is here so the match says so rather than guessing at a field.
        Shape::Union(_) => return Err(Refusal::not_built("a `#[derive(Eq)]` on a union")),
    }
    Ok(format!("impl{generics} Eq for {self_ty} {{}}\n"))
}

/// The floats inside a field's type, which are what an `Eq` impl cannot carry.
fn eq_element_of(holder: &str, ty: &TySrc, described: &str, what: &str) -> Result<(), Refusal> {
    if let TySrc::Float(float) = ty {
        return Err(Refusal::new(
            Code::TRAIT_NOT_IMPLEMENTED,
            format!(
                "the trait bound `{}: Eq` is not satisfied: `{}` is a float, and a float is only `PartialEq` — {} `{described}` of `{holder}`",
                float.name(),
                float.name(),
                what
            ),
        ));
    }
    match container_of(ty) {
        Some(container) => eq_element_of(holder, container.inner(), described, "element of field"),
        None => Ok(()),
    }
}

/// `impl Ord for S { fn cmp(&self, other: &S) -> core::cmp::Ordering { … } }`: rustc's
/// lexicographic order — the first field that differs decides, and a field reached
/// only when every field before it is equal.
fn ord_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Ord")?;
    if let Shape::Enum(enumeration) = shape {
        return ord_enum(enumeration, &generics, &self_ty);
    }
    let mut lines = Vec::new();
    let mut names = Names::default();
    for field in struct_fields(shape) {
        ord_value(shape.name(), &field.ty, &place("self", field), &place("other", field), &mut lines, 0, &mut names)?;
    }
    let body = match lines.is_empty() {
        true => "        core::cmp::Ordering::Equal".to_owned(),
        false => format!("{}\n        core::cmp::Ordering::Equal", lines.join("\n")),
    };
    Ok(format!(
        "impl{generics} Ord for {self_ty} {{\n    fn cmp(&self, other: &{self_ty}) -> core::cmp::Ordering {{\n{body}\n    }}\n}}\n"
    ))
}

/// One field's place in the order, as statements that answer `Less`/`Greater` at
/// the first difference and fall through when the two values are equal.
///
/// A container is compared the way rustc's `Ord` compares one: a vector and an
/// array lexicographically — element by element, then the shorter one first — an
/// `Option` with `None` before every `Some`, a `Box` by its pointee.
fn ord_value(
    holder: &str,
    ty: &TySrc,
    left: &str,
    right: &str,
    lines: &mut Vec<String>,
    depth: usize,
    names: &mut Names,
) -> Result<(), Refusal> {
    let pad = " ".repeat(8 + depth * 4);
    if let Some(container) = container_of(ty) {
        let inner = container.inner();
        match container {
            Container::Vec(_) => {
                ordered(holder, inner, "Ord")?;
                let index = names.next("i");
                lines.push(format!("{pad}let mut {index}: usize = 0;"));
                lines.push(format!("{pad}while {index} < {left}.len() && {index} < {right}.len() {{"));
                let inner_pad = format!("{pad}    ");
                let (element_left, element_right) =
                    slot_operands(&inner_pad, inner, left, right, &index.to_string(), lines, names);
                ord_value(holder, inner, &element_left, &element_right, lines, depth + 1, names)?;
                lines.push(format!("{pad}    {index} = {index} + 1;"));
                lines.push(format!("{pad}}}"));
                lines.push(format!("{pad}if {left}.len() < {right}.len() {{ return core::cmp::Ordering::Less; }}"));
                lines.push(format!("{pad}if {right}.len() < {left}.len() {{ return core::cmp::Ordering::Greater; }}"));
            }
            Container::Array(_, len) => {
                ordered(holder, inner, "Ord")?;
                for index in 0..len {
                    let (element_left, element_right) = slot_operands(&pad, inner, left, right, &index.to_string(), lines, names);
                    ord_value(holder, inner, &element_left, &element_right, lines, depth, names)?;
                }
            }
            Container::Option(_) => {
                ordered(holder, inner, "Ord")?;
                let a = names.next("a");
                let b = names.next("b");
                let left_ref = names.next("r");
                let right_ref = names.next("r");
                lines.push(format!("{pad}let {left_ref} = &{left};"));
                lines.push(format!("{pad}let {right_ref} = &{right};"));
                lines.push(format!("{pad}if {left_ref}.is_none() != {right_ref}.is_none() {{"));
                lines.push(format!(
                    "{pad}    if {left_ref}.is_none() {{ return core::cmp::Ordering::Less; }} else {{ return core::cmp::Ordering::Greater; }}"
                ));
                lines.push(format!("{pad}}}"));
                lines.push(format!("{pad}match {left_ref} {{"));
                lines.push(format!("{pad}    Some({a}) => match {right_ref} {{"));
                lines.push(format!("{pad}        Some({b}) => {{"));
                ord_value(holder, inner, &payload_operand(inner, &a), &payload_operand(inner, &b), lines, depth + 2, names)?;
                lines.push(format!("{pad}        }}"));
                lines.push(format!("{pad}        None => {{}}"));
                lines.push(format!("{pad}    }},"));
                lines.push(format!("{pad}    None => {{}}"));
                lines.push(format!("{pad}}}"));
            }
            Container::Boxed(_) => {
                ord_value(holder, inner, &format!("(*{left})"), &format!("(*{right})"), lines, depth, names)?;
            }
        }
        return Ok(());
    }
    ordered(holder, ty, "Ord")?;
    match ty {
        TySrc::Ref { of, .. } if binds_through_ref(of) => {
            // As in `eq_value`: compare the references, whose `<` is the
            // pointee's `PartialOrd` forwarded, not a read through them.
            lines.push(format!("{pad}if {left} < {right} {{ return core::cmp::Ordering::Less; }}"));
            lines.push(format!("{pad}if {right} < {left} {{ return core::cmp::Ordering::Greater; }}"));
            Ok(())
        }
        TySrc::Ref { of, .. } if !matches!(**of, TySrc::Str) => {
            ord_value(holder, of, &format!("(*{left})"), &format!("(*{right})"), lines, depth, names)
        }
        _ => {
            lines.push(format!("{pad}if {left} < {right} {{ return core::cmp::Ordering::Less; }}"));
            lines.push(format!("{pad}if {right} < {left} {{ return core::cmp::Ordering::Greater; }}"));
            Ok(())
        }
    }
}

/// Whether `<` on this field decides an order this build computes. A float has no
/// `Ord` — rustc's own `E0277` — and a field this build has no order for is
/// refused by name rather than compared as if it had one.
fn ordered(holder: &str, ty: &TySrc, trait_name: &str) -> Result<(), Refusal> {
    match ty {
        TySrc::Float(float) => Err(Refusal::new(
            Code::TRAIT_NOT_IMPLEMENTED,
            format!(
                "the trait bound `{}: Ord` is not satisfied: `{}` has no total order (`NaN`), so `{}` cannot derive `{trait_name}` with this field",
                float.name(),
                float.name(),
                holder
            ),
        )),
        // Any reference is ordered by its pointee: the order of a reference is
        // its pointee's, and `<` on two `&A` is the comparison rustc's
        // `PartialOrd for &A` forwards to. The walks that call this dereference
        // a reference field and re-ask about the pointee, so a float or an
        // unorderable type behind one is still refused there; `&str` keeps its
        // leaf compare in `ord_value`/`lt_value`, which special-case it. (The
        // lifetime that would have been written is erased before this table
        // sees the field — `&OsStr` in clap_lex's `ParsedArg` is the case.)
        TySrc::Ref { .. } => Ok(()),
        TySrc::Ptr { .. } | TySrc::Ref { .. } | TySrc::Fn { .. } | TySrc::Array { .. } => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{holder}` with a field of type {}",
            describe(ty)
        ))),
        TySrc::Unsupported(text) => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{holder}` with a field of type {text}"
        ))),
        _ => Ok(()),
    }
}

fn ord_enum(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut arms = Vec::new();
    let mut names = Names::default();
    for (index, variant) in enumeration.variants.iter().enumerate() {
        let mut binds = Vec::new();
        for field in &variant.fields {
            // A float has no total order, which is rustc's own refusal for an
            // `Ord` derive over one — the same rule the struct arm applies.
            if let TySrc::Float(float) = &field.ty {
                return Err(Refusal::new(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    format!(
                        "the trait bound `{}: Ord` is not satisfied: `{}` has no total order (`NaN`), so `{}` cannot derive `Ord` with the payload of `{}`",
                        float.name(),
                        float.name(),
                        enumeration.name,
                        variant.name
                    ),
                ));
            }
            binds.push(format!("a{}", field.index));
        }
        let pattern = variant_pattern(&enumeration.name, variant, &binds);
        // Against every other variant the answer is the variants' own order, which
        // is the order they are declared in — rustc's rule, and the reason the
        // second field is only read when the tags agree.
        let mut inner = Vec::new();
        for (other_index, other) in enumeration.variants.iter().enumerate() {
            let other_binds: Vec<String> = match other_index == index {
                true => (0..other.fields.len()).map(|field| format!("b{field}")).collect(),
                false => vec!["_".to_owned(); other.fields.len()],
            };
            let other_pattern = variant_pattern(&enumeration.name, other, &other_binds);
            let answer = match other_index.cmp(&index) {
                std::cmp::Ordering::Less => "core::cmp::Ordering::Greater".to_owned(),
                std::cmp::Ordering::Greater => "core::cmp::Ordering::Less".to_owned(),
                std::cmp::Ordering::Equal => {
                    // A payload is ordered by the same walk a field of its type
                    // is, read where the match bound it.
                    let mut lines = Vec::new();
                    for field in &variant.fields {
                        ord_value(
                            &enumeration.name,
                            &field.ty,
                            &payload_place(&field.ty, &format!("a{}", field.index)),
                            &payload_place(&field.ty, &format!("b{}", field.index)),
                            &mut lines,
                            3,
                            &mut names,
                        )?;
                    }
                    match lines.is_empty() {
                        true => "core::cmp::Ordering::Equal".to_owned(),
                        false => format!("{{\n{}\n                    core::cmp::Ordering::Equal\n                }}", lines.join("\n")),
                    }
                }
            };
            inner.push(format!("                {other_pattern} => {answer},"));
        }
        arms.push(format!(
            "            {pattern} => match other {{\n{}\n            }},",
            inner.join("\n")
        ));
    }
    Ok(format!(
        "impl{generics} Ord for {self_ty} {{\n    fn cmp(&self, other: &{self_ty}) -> core::cmp::Ordering {{\n        match self {{\n{}\n        }}\n    }}\n}}\n",
        arms.join("\n")
    ))
}

/// `impl PartialOrd for S`: `lt` is the same lexicographic walk `cmp` does, and
/// `le`/`gt`/`ge` are written from it — the four methods rustc's `PartialOrd`
/// declares, because this build has no `Option<Ordering>` to return `partial_cmp`
/// in.
fn partial_ord_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "PartialOrd")?;
    let mut lines = Vec::new();
    let mut names = Names::default();
    if let Shape::Struct(_) = shape {
        for field in struct_fields(shape) {
            lt_value(shape.name(), &field.ty, &place("self", field), &place("other", field), &mut lines, 0, &mut names)?;
        }
    } else if let Shape::Enum(enumeration) = shape {
        return partial_ord_enum(enumeration, &generics, &self_ty);
    }
    let less = match lines.is_empty() {
        true => "        false".to_owned(),
        false => format!("{}\n        false", lines.join("\n")),
    };
    Ok(format!(
        "impl{generics} PartialOrd for {self_ty} {{\n    fn lt(&self, other: &{self_ty}) -> bool {{\n{less}\n    }}\n    fn le(&self, other: &{self_ty}) -> bool {{\n        if other.lt(self) {{ false }} else {{ true }}\n    }}\n    fn gt(&self, other: &{self_ty}) -> bool {{\n        other.lt(self)\n    }}\n    fn ge(&self, other: &{self_ty}) -> bool {{\n        if self.lt(other) {{ false }} else {{ true }}\n    }}\n}}\n"
    ))
}

/// One field's `lt` answer, as statements that answer `true`/`false` at the first
/// difference and fall through when the two values are equal — the same walk
/// [`ord_value`] does, answering a `bool`.
fn lt_value(
    holder: &str,
    ty: &TySrc,
    left: &str,
    right: &str,
    lines: &mut Vec<String>,
    depth: usize,
    names: &mut Names,
) -> Result<(), Refusal> {
    let pad = " ".repeat(8 + depth * 4);
    // `NaN` has no place in an order, and this build's `PartialOrd` has no
    // `Option<Ordering>` to answer "nothing" in: refused wherever the float sits.
    if let Some(float) = float_in(ty) {
        return Err(Refusal::not_built(format!(
            "a `#[derive(PartialOrd)]` on `{holder}` with a field of type `{}`: rustc's `partial_cmp` answers nothing for a `NaN` pair, and this build's `PartialOrd` — `lt`/`le`/`gt`/`ge`, with no `Option<Ordering>` to answer in — would answer `Equal`. Refused rather than answered wrongly",
            float
        )));
    }
    if let Some(container) = container_of(ty) {
        let inner = container.inner();
        match container {
            Container::Vec(_) => {
                ordered(holder, inner, "PartialOrd")?;
                let index = names.next("i");
                lines.push(format!("{pad}let mut {index}: usize = 0;"));
                lines.push(format!("{pad}while {index} < {left}.len() && {index} < {right}.len() {{"));
                let inner_pad = format!("{pad}    ");
                let (element_left, element_right) =
                    slot_operands(&inner_pad, inner, left, right, &index.to_string(), lines, names);
                lt_value(holder, inner, &element_left, &element_right, lines, depth + 1, names)?;
                lines.push(format!("{pad}    {index} = {index} + 1;"));
                lines.push(format!("{pad}}}"));
                lines.push(format!("{pad}if {left}.len() < {right}.len() {{ return true; }}"));
                lines.push(format!("{pad}if {right}.len() < {left}.len() {{ return false; }}"));
            }
            Container::Array(_, len) => {
                ordered(holder, inner, "PartialOrd")?;
                for index in 0..len {
                    let (element_left, element_right) = slot_operands(&pad, inner, left, right, &index.to_string(), lines, names);
                    lt_value(holder, inner, &element_left, &element_right, lines, depth, names)?;
                }
            }
            Container::Option(_) => {
                ordered(holder, inner, "PartialOrd")?;
                let a = names.next("a");
                let b = names.next("b");
                let left_ref = names.next("r");
                let right_ref = names.next("r");
                lines.push(format!("{pad}let {left_ref} = &{left};"));
                lines.push(format!("{pad}let {right_ref} = &{right};"));
                lines.push(format!("{pad}if {left_ref}.is_none() != {right_ref}.is_none() {{"));
                lines.push(format!("{pad}    if {left_ref}.is_none() {{ return true; }} else {{ return false; }}"));
                lines.push(format!("{pad}}}"));
                lines.push(format!("{pad}match {left_ref} {{"));
                lines.push(format!("{pad}    Some({a}) => match {right_ref} {{"));
                lines.push(format!("{pad}        Some({b}) => {{"));
                lt_value(holder, inner, &payload_operand(inner, &a), &payload_operand(inner, &b), lines, depth + 2, names)?;
                lines.push(format!("{pad}        }}"));
                lines.push(format!("{pad}        None => {{}}"));
                lines.push(format!("{pad}    }},"));
                lines.push(format!("{pad}    None => {{}}"));
                lines.push(format!("{pad}}}"));
            }
            Container::Boxed(_) => {
                lt_value(holder, inner, &format!("(*{left})"), &format!("(*{right})"), lines, depth, names)?;
            }
        }
        return Ok(());
    }
    ordered(holder, ty, "PartialOrd")?;
    match ty {
        TySrc::Ref { of, .. } if binds_through_ref(of) => {
            // As in `eq_value`: compare the references, whose `<` forwards.
            lines.push(format!("{pad}if {left} < {right} {{ return true; }}"));
            lines.push(format!("{pad}if {right} < {left} {{ return false; }}"));
            Ok(())
        }
        TySrc::Ref { of, .. } if !matches!(**of, TySrc::Str) => {
            lt_value(holder, of, &format!("(*{left})"), &format!("(*{right})"), lines, depth, names)
        }
        _ => {
            lines.push(format!("{pad}if {left} < {right} {{ return true; }}"));
            lines.push(format!("{pad}if {right} < {left} {{ return false; }}"));
            Ok(())
        }
    }
}

/// The float a type holds, wherever it sits: a field, a container's element, or a
/// pointee. `None` when the type holds none.
fn float_in(ty: &TySrc) -> Option<&'static str> {
    match ty {
        TySrc::Float(float) => Some(float.name()),
        TySrc::Ref { of, .. } => float_in(of),
        _ => container_of(ty).and_then(|container| float_in(container.inner())),
    }
}

fn partial_ord_enum(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut arms = Vec::new();
    let mut names = Names::default();
    for (index, variant) in enumeration.variants.iter().enumerate() {
        let mut binds = Vec::new();
        for field in &variant.fields {
            // `NaN` has no place in an order, and this build's `PartialOrd` has no
            // `Option<Ordering>` to answer "nothing" in: refused, as the struct arm
            // refuses it.
            if let TySrc::Float(float) = &field.ty {
                return Err(Refusal::not_built(format!(
                    "a `#[derive(PartialOrd)]` on enum `{}` with a payload of type `{}` in `{}`: rustc's `partial_cmp` answers nothing for a `NaN` pair, and this build's `PartialOrd` — `lt`/`le`/`gt`/`ge`, with no `Option<Ordering>` to answer in — would answer `Equal`. Refused rather than answered wrongly",
                    enumeration.name,
                    float.name(),
                    variant.name
                )));
            }
            binds.push(format!("a{}", field.index));
        }
        let pattern = variant_pattern(&enumeration.name, variant, &binds);
        let mut inner = Vec::new();
        for (other_index, other) in enumeration.variants.iter().enumerate() {
            let other_binds: Vec<String> = match other_index == index {
                true => (0..other.fields.len()).map(|field| format!("b{field}")).collect(),
                false => vec!["_".to_owned(); other.fields.len()],
            };
            let other_pattern = variant_pattern(&enumeration.name, other, &other_binds);
            let answer = match other_index.cmp(&index) {
                std::cmp::Ordering::Less => "false".to_owned(),
                std::cmp::Ordering::Greater => "true".to_owned(),
                std::cmp::Ordering::Equal => {
                    // A payload's `lt` is the same walk a field of its type takes,
                    // read where the match bound it.
                    let mut lines = Vec::new();
                    for field in &variant.fields {
                        lt_value(
                            &enumeration.name,
                            &field.ty,
                            &payload_place(&field.ty, &format!("a{}", field.index)),
                            &payload_place(&field.ty, &format!("b{}", field.index)),
                            &mut lines,
                            3,
                            &mut names,
                        )?;
                    }
                    match lines.is_empty() {
                        true => "false".to_owned(),
                        false => format!("{{\n{}\n                    false\n                }}", lines.join("\n")),
                    }
                }
            };
            inner.push(format!("                {other_pattern} => {answer},"));
        }
        arms.push(format!("            {pattern} => match other {{\n{}\n            }},", inner.join("\n")));
    }
    Ok(format!(
        "impl{generics} PartialOrd for {self_ty} {{\n    fn lt(&self, other: &{self_ty}) -> bool {{\n        match self {{\n{}\n        }}\n    }}\n    fn le(&self, other: &{self_ty}) -> bool {{\n        if other.lt(self) {{ false }} else {{ true }}\n    }}\n    fn gt(&self, other: &{self_ty}) -> bool {{\n        other.lt(self)\n    }}\n    fn ge(&self, other: &{self_ty}) -> bool {{\n        if self.lt(other) {{ false }} else {{ true }}\n    }}\n}}\n",
        arms.join("\n")
    ))
}

/// `impl core::fmt::Debug`: rustc's three shapes, the field list in declaration
/// order, and each field through `{:?}` — which is the impl's own answer for a
/// nested type.
fn debug_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Debug")?;
    let body = debug_body(shape)?;
    Ok(format!(
        "impl{generics} core::fmt::Debug for {self_ty} {{\n    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {{\n{body}\n        core::fmt::Result::Ok(())\n    }}\n}}\n"
    ))
}

fn debug_body(shape: &Shape) -> Result<String, Refusal> {
    let mut lines = Vec::new();
    let mut names = Names::default();
    match shape {
        Shape::Union(_) => return Err(Refusal::not_built("a `#[derive(Debug)]` on a union")),
        Shape::Struct(structure) => {
            for field in &structure.fields {
                debug_check(shape, &field.ty)?;
            }
            let pretty = names.next("pretty");
            lines.push(format!("        let {pretty}: bool = f.alternate();"));
            lines.push(format!("        f.write_str({:?});", structure.name));
            if !structure.fields.is_empty() {
                let named = structure.style == FieldsStyle::Named;
                lines.push(format!("        f.write_str({:?});", if named { " {" } else { "(" }));
                if named {
                    lines.push(format!("        if {pretty} {{"));
                    lines.push("            f.pretty_indent(1);".to_owned());
                    lines.push("            f.pretty_break();".to_owned());
                    lines.push("        } else {".to_owned());
                    lines.push("            f.write_str(\" \");".to_owned());
                    lines.push("        }".to_owned());
                } else {
                    lines.push(format!("        if {pretty} {{"));
                    lines.push("            f.pretty_indent(1);".to_owned());
                    lines.push("            f.pretty_break();".to_owned());
                    lines.push("        }".to_owned());
                }
                let last = structure.fields.len() - 1;
                for (index, field) in structure.fields.iter().enumerate() {
                    if named {
                        lines.push(format!("        f.write_str({:?});", format!("{}: ", field.describe())));
                    }
                    debug_value(shape, &field.ty, &place("self", field), &mut lines, 2, &mut names, &pretty)?;
                    lines.push(format!("        if {pretty} {{"));
                    lines.push("            f.write_str(\",\");".to_owned());
                    if index == last {
                        lines.push("            f.pretty_indent(-1);".to_owned());
                        lines.push("            f.pretty_break();".to_owned());
                    } else {
                        lines.push("            f.pretty_break();".to_owned());
                    }
                    lines.push("        } else {".to_owned());
                    // A named struct's closing brace wants the space the last
                    // field leaves; a tuple struct's `)` does not.
                    lines.push(format!(
                        "            f.write_str({:?});",
                        match (index == last, named) {
                            (true, true) => " ",
                            (true, false) => "",
                            (false, _) => ", ",
                        }
                    ));
                    lines.push("        }".to_owned());
                }
                lines.push(format!("        f.write_str({:?});", if named { "}" } else { ")" }));
            }
        }
        Shape::Enum(enumeration) => {
            let pretty = names.next("pretty");
            lines.push(format!("        let {pretty}: bool = f.alternate();"));
            let mut arms = Vec::new();
            for variant in &enumeration.variants {
                let mut binds = Vec::new();
                for field in &variant.fields {
                    debug_check(shape, &field.ty)?;
                    binds.push(format!("v{}", field.index));
                }
                let pattern = variant_pattern(&enumeration.name, variant, &binds);
                let mut arm = vec![format!("                f.write_str({:?});", variant.name)];
                if !variant.fields.is_empty() {
                    let named = variant.style == FieldsStyle::Named;
                    arm.push(format!("                f.write_str({:?});", if named { " {" } else { "(" }));
                    arm.push(format!("                if {pretty} {{"));
                    arm.push("                    f.pretty_indent(1);".to_owned());
                    arm.push("                    f.pretty_break();".to_owned());
                    if named {
                        arm.push("                } else {".to_owned());
                        arm.push("                    f.write_str(\" \");".to_owned());
                    }
                    arm.push("                }".to_owned());
                    let last = variant.fields.len() - 1;
                    for (index, field) in variant.fields.iter().enumerate() {
                        if named {
                            arm.push(format!("                f.write_str({:?});", format!("{}: ", field.describe())));
                        }
                        // A container payload walks *into* the value, so a payload
                        // `match self` bound by reference has to be dereferenced
                        // first: `v0.iter()` on a `&Vec<T>` asks the reference for
                        // its element and typeck refuses it ("indexing `&{array}`").
                        // A scalar keeps the bare binding, whose `{:?}` is the
                        // reference's own forwarding.
                        let field_place = match container_of(&field.ty).is_some() {
                            true => payload_place(&field.ty, &format!("v{}", field.index)),
                            false => format!("v{}", field.index),
                        };
                        debug_value(shape, &field.ty, &field_place, &mut arm, 4, &mut names, &pretty)?;
                        arm.push(format!("                if {pretty} {{"));
                        arm.push("                    f.write_str(\",\");".to_owned());
                        if index == last {
                            arm.push("                    f.pretty_indent(-1);".to_owned());
                            arm.push("                    f.pretty_break();".to_owned());
                        } else {
                            arm.push("                    f.pretty_break();".to_owned());
                        }
                        arm.push("                } else {".to_owned());
                        arm.push(format!(
                            "                    f.write_str({:?});",
                            match (index == last, named) {
                                (true, true) => " ",
                                (true, false) => "",
                                (false, _) => ", ",
                            }
                        ));
                        arm.push("                }".to_owned());
                    }
                    arm.push(format!("                f.write_str({:?});", if named { "}" } else { ")" }));
                }
                arms.push(format!("            {pattern} => {{\n{}\n            }}", arm.join("\n")));
            }
            lines.push(format!("        match self {{\n{}\n        }}", arms.join("\n")));
        }
    }
    Ok(lines.join("\n"))
}

/// The type argument of a `PhantomData<..>` field, when the field is one.
///
/// `core::marker::PhantomData<&'h [u8]>` is written with its path (`memchr`) and
/// `PhantomData<T>` without, and both are the same declaration: the last segment
/// decides.
fn phantom_argument(ty: &TySrc) -> Option<&TySrc> {
    let TySrc::App { name, args } = ty else { return None };
    let last = name.rsplit("::").next().unwrap_or(name);
    match args.as_slice() {
        [only] if last == "PhantomData" => Some(only),
        _ => None,
    }
}

/// The type argument a `PhantomData` application names, as the source spells it,
/// or `None` when the field is not one.
///
/// `PhantomData<T>`'s `{:?}` is `PhantomData<` + rustc's `type_name` for `T` +
/// `>`, and the name is the *instantiation's*: `struct P<T>(PhantomData<T>)` prints
/// `PhantomData<u8>` for `P<u8>` and `PhantomData<u64>` for `P<u64>`, one
/// declaration and two texts. So the printer calls `type_name` rather than
/// spelling the answer here, and the text is computed where the type is settled —
/// which is the only place a parameter like `T` has an answer at all. The
/// argument's source spelling is exactly what the turbofish takes: `T`, `Foo`,
/// `&[u8]`, `Option<u8>`.
fn phantom_debug_argument(ty: &TySrc) -> Option<String> {
    phantom_argument(ty).map(|inner| inner.spelling())
}

/// Whether `{:?}` writes this type in this build: a leaf the formatter has, or a
/// container of one.
fn debug_check(shape: &Shape, ty: &TySrc) -> Result<(), Refusal> {
    let holder = shape.name();
    match container_of(ty) {
        Some(container) => {
            // A `Box` is unwrapped here as in the other walks: the pointee is
            // printed through a dereference place (`(*self.field)`), and an array
            // behind the box (`Box<[Mask; 256]>`, memchr's `Finder`) prints element
            // by element exactly as the array itself does. A *struct* behind the box
            // does not come out this way — a `Box<Inner<T>>` field refuses later, at
            // the place rule ("moving a value out of a box reached through a field"),
            // which is a gap of its own and not a promise this check makes.
            //
            // One container inside another is looked through rather than refused:
            // printing reads nothing it owns, so the walk that prints a vector's
            // element prints a vector's element again as deep as the type nests —
            // `Vec<Vec<AnyValue>>` is `clap_builder`'s `MatchedArg.vals`, and
            // `Option<Option<Str>>` its `Arg::help_heading`. What a container's
            // element may itself contain is this recursion's question, not a
            // boundary: `[Vec<i64>; 2]` prints by borrowing each slot, and the
            // element of a `Vec` arrives as the reference its `iter` hands.
            debug_check(shape, container.inner())
        }
        None => match ty {
            TySrc::Unit | TySrc::Int(_) | TySrc::Float(_) | TySrc::Bool | TySrc::Char | TySrc::Str | TySrc::Ptr { .. } => Ok(()),
            // A function pointer's `{:?}` is the function's address, which the
            // formatter writes through the same one-word leaf a `*const T` takes
            // — clap_builder's `deferred: Option<fn(Self) -> Self>`. Nothing
            // about the signature has to be read: the address is the value, and
            // how a caller reads the two ends of it is the type's business, not
            // the printer's.
            TySrc::Fn { .. } => Ok(()),
            // A reference prints the value it points at, which this build prints
            // for a `&str` (quoted and escaped) and for a reference to a type that
            // has a `Debug` impl of its own.
            TySrc::Ref { of, .. } => debug_check(shape, of),
            // An array whose length is not a literal here (`[u8; CAP]`) prints
            // by walking it, as a vector does: the length is the type's, and
            // the walk needs no number this table cannot read.
            TySrc::Array { elem, .. } => debug_check(shape, elem),
            // A slice prints through `{:?}` on the slice itself, the leaf the
            // formatter already writes for a byte slice (memchr's `&[u8]`
            // haystack fields): the element check is the array's.
            TySrc::Slice { of, .. } => debug_check(shape, of),
            // A tuple is its own `Debug` shape — elements between parentheses,
            // one comma-joined list, a one-element tuple keeping its trailing
            // comma — which the formatter's lowering already writes for any
            // arity, so the derive hands the whole tuple to `{:?}` rather than
            // walking it as an array or naming numeric fields. The elements are
            // the check, as an array's are: `Str` is clap_builder's
            // `aliases: Vec<(Str, bool)>`.
            TySrc::Tuple(items) => {
                for item in items {
                    debug_check(shape, item)?;
                }
                Ok(())
            }
            TySrc::Named(_) | TySrc::Path(_) => Ok(()),
            TySrc::App { name, .. } if name == "String" => Ok(()),
            // A trait object prints through its vtable, which the formatter's `{:?}`
            // leaf reaches: `Box<dyn Error + Send + Sync>` and `&dyn Error` both write
            // the pointee's `Debug` (`BOOM` from an impl that writes `BOOM`). Whether
            // the object's own bounds promise `Debug` is the checker's question and
            // its answer is rustc's: a `&dyn Shape` with no `Debug` bound is
            // `E0277: dyn Shape doesn't implement Debug` at the `{:?}`, not a refusal
            // of a program rustc compiles. clap_builder's `ErrorInner.source` is this
            // shape.
            TySrc::Dyn { .. } => Ok(()),
            // `PhantomData<T>` prints its own type argument: the printer asks
            // `core::any::type_name` for it, so the argument's name is the
            // instantiation's and nothing here has to spell it.
            _ if phantom_argument(ty).is_some() => Ok(()),
            // Any other type with arguments — `Inner<u8>`, memchr's
            // `generic::One<__m128i>` — prints through its own `Debug` impl, the
            // same delegation a `Named` field gets: the source names the type, and
            // whether that impl exists for this instantiation (its own bound on the
            // argument, or the argument's `Debug`) is the checker's question. Its
            // answer is rustc's `E0277`, not a refusal of a program rustc compiles.
            TySrc::App { .. } => Ok(()),
            _ => Err(Refusal::not_built(format!(
                "a `#[derive(Debug)]` on `{holder}` with a field of type {}: this build's `{{:?}}` writes an integer, a `bool`, a `char`, a `&str`, a `String` and a type with its own `Debug` impl, and has no leaf for this one",
                describe(ty)
            ))),
        },
    }
}

/// One value's `{:?}`, written to `f` in the pieces rustc's `Debug` writes — a
/// container is printed element by element between its own brackets, so a `Vec`
/// comes out `[1, 2]` and an `Option` `Some(1)` or `None`.
fn debug_value(
    shape: &Shape,
    ty: &TySrc,
    place: &str,
    lines: &mut Vec<String>,
    depth: usize,
    names: &mut Names,
    pretty: &str,
) -> Result<(), Refusal> {
    let pad = " ".repeat(depth * 4);
    match container_of(ty) {
        Some(Container::Vec(inner)) => {
            let first = names.next("first");
            let item = names.next("item");
            lines.push(format!("{pad}f.write_str(\"[\");"));
            lines.push(format!("{pad}if {pretty} {{ f.pretty_indent(1); }}"));
            lines.push(format!("{pad}let mut {first}: bool = true;"));
            lines.push(format!("{pad}for {item} in {place}.iter() {{"));
            lines.push(format!(
                "{pad}    if {pretty} {{ f.pretty_break(); }} else if !{first} {{ f.write_str(\", \"); }}"
            ));
            lines.push(format!("{pad}    {first} = false;"));
            debug_value(shape, inner, &item, lines, depth + 1, names, pretty)?;
            lines.push(format!("{pad}    if {pretty} {{ f.write_str(\",\"); }}"));
            lines.push(format!("{pad}}}"));
            lines.push(format!("{pad}if {pretty} {{ f.pretty_indent(-1); if !{first} {{ f.pretty_break(); }} }}"));
            lines.push(format!("{pad}f.write_str(\"]\");"));
        }
        Some(Container::Array(inner, len)) => {
            lines.push(format!("{pad}f.write_str(\"[\");"));
            lines.push(format!("{pad}if {pretty} {{ f.pretty_indent(1); }}"));
            for index in 0..len {
                if index > 0 {
                    lines.push(format!("{pad}if {pretty} {{ f.pretty_break(); }} else {{ f.write_str(\", \"); }}"));
                } else {
                    lines.push(format!("{pad}if {pretty} {{ f.pretty_break(); }}"));
                }
                // An element that is itself a container is borrowed first: the
                // slot's own place (`self.field[0]`) is what a scalar's `{:?}`
                // reads, and a container's walk wants the reference its `iter`
                // or its `match` reads through — `[Vec<i64>; 2]` is the field
                // this arm is written for.
                match container_of(inner).is_some() {
                    true => {
                        let borrow = names.next("e");
                        lines.push(format!("{pad}let {borrow} = &{place}[{index}];"));
                        debug_value(shape, inner, &format!("(*{borrow})"), lines, depth, names, pretty)?;
                    }
                    false => debug_value(shape, inner, &format!("{place}[{index}]"), lines, depth, names, pretty)?,
                }
                lines.push(format!("{pad}if {pretty} {{ f.write_str(\",\"); }}"));
            }
            match len {
                0 => lines.push(format!("{pad}if {pretty} {{ f.pretty_indent(-1); }}")),
                _ => lines.push(format!("{pad}if {pretty} {{ f.pretty_indent(-1); f.pretty_break(); }}")),
            }
            lines.push(format!("{pad}f.write_str(\"]\");"));
        }
        Some(Container::Option(inner)) => {
            // The option is borrowed before it is matched, as `clone_value`'s own
            // `Option` arm does: a field behind `&self` is a place the borrow owns,
            // so matching it by value is a move out of it (`E0507`) for every payload
            // that is not `Copy`. Matching `&Option<T>` binds the payload as its
            // reference, which each leaf below already prints through.
            let borrowed = names.next("r");
            let item = names.next("item");
            lines.push(format!("{pad}let {borrowed} = &{place};"));
            lines.push(format!("{pad}match {borrowed} {{"));
            lines.push(format!("{pad}    Some({item}) => {{"));
            lines.push(format!("{pad}        f.write_str(\"Some(\");"));
            lines.push(format!("{pad}        if {pretty} {{ f.pretty_indent(1); f.pretty_break(); }}"));
            debug_value(shape, inner, &item, lines, depth + 2, names, pretty)?;
            lines.push(format!(
                "{pad}        if {pretty} {{ f.write_str(\",\"); f.pretty_indent(-1); f.pretty_break(); }}"
            ));
            lines.push(format!("{pad}        f.write_str(\")\");"));
            lines.push(format!("{pad}    }}"));
            lines.push(format!("{pad}    None => {{ f.write_str(\"None\"); }}"));
            lines.push(format!("{pad}}}"));
        }
        Some(Container::Boxed(inner)) => match inner {
            // A boxed object prints through the object's own `Debug`, which the
            // formatter's `{:?}` writes for a `Box<dyn T>` place — the box is the
            // object pair and `{:?}` already opens it, so a `(*place)` here would ask
            // the pair itself to be dereferenced (`E0614`). clap_builder's
            // `ErrorInner.source` holds this shape behind an `Option`.
            TySrc::Dyn { .. } => lines.push(format!(
                "{pad}if {pretty} {{ write!(f, \"{{:#?}}\", {place}); }} else {{ write!(f, \"{{:?}}\", {place}); }}"
            )),
            // A pointee the walk does not open — a named type (`Box<Payload>`) or an
            // applied one (`Box<String>`, `Box<Inner<T>>`) — prints through `Box`'s
            // forwarding impl on the *place*, as rustc's derive writes
            // `&self.field` and never `*self.field`: reading the pointee out of a
            // box a reference reaches is a move out of borrowed storage, rustc's
            // `E0507`, and the refusal `debug_check` names for `Box<Inner<T>>`.
            // csv 1.4.0's `Error(Box<ErrorKind>)` is this arm. A container behind
            // the box keeps the walk below (its `{:?}` under `{:#?}` is the walk's
            // own layout), and so does a `PhantomData`, whose text is its
            // argument's name rather than a value.
            TySrc::Named(_) | TySrc::Path(_) => lines.push(format!(
                "{pad}if {pretty} {{ write!(f, \"{{:#?}}\", {place}); }} else {{ write!(f, \"{{:?}}\", {place}); }}"
            )),
            TySrc::App { .. } if container_of(inner).is_none() && phantom_argument(inner).is_none() => lines.push(format!(
                "{pad}if {pretty} {{ write!(f, \"{{:#?}}\", {place}); }} else {{ write!(f, \"{{:?}}\", {place}); }}"
            )),
            _ => debug_value(shape, inner, &format!("(*{place})"), lines, depth, names, pretty)?,
        },
        None => match ty {
            // An array of non-literal length walks by `iter()`, the vector's
            // loop: the indices are the type's own, not a literal to unroll.
            TySrc::Array { elem, .. } => {
                let first = names.next("first");
                let item = names.next("item");
                lines.push(format!("{pad}f.write_str(\"[\");"));
                lines.push(format!("{pad}let mut {first}: bool = true;"));
                lines.push(format!("{pad}for {item} in {place}.iter() {{"));
                lines.push(format!("{pad}    if {first} {{ {first} = false; }} else {{ f.write_str(\", \"); }}"));
                // The loop hands a reference, so a container element is walked
                // through its pointee and a scalar element prints the reference.
                match container_of(elem).is_some() {
                    true => debug_value(shape, elem, &format!("(*{item})"), lines, depth + 1, names, pretty)?,
                    false => debug_value(shape, elem, &item, lines, depth + 1, names, pretty)?,
                }
                lines.push(format!("{pad}}}"));
                lines.push(format!("{pad}f.write_str(\"]\");"));
            }
            // A reference to a named type prints through the reference itself —
            // `{:?}` on a `&A` is `A`'s `Debug` forwarded — not through a read
            // of `*place`, which this build refuses for a non-`Copy` pointee.
            TySrc::Ref { of, .. } if binds_through_ref(of) => {
                lines.push(format!("{pad}write!(f, \"{{:?}}\", {place});"));
            }
            TySrc::Ref { of, .. } if !matches!(**of, TySrc::Str) => {
                debug_value(shape, of, &format!("(*{place})"), lines, depth, names, pretty)?;
            }
            // `PhantomData<T>`'s `{:?}` is `PhantomData<` + the instantiation's
            // `type_name` + `>`: no value is read, because there is none. The
            // name is asked of the type rather than spelled here, because it is
            // the *instantiation's* — `P<u8>` and `P<u64>` are one declaration
            // and two texts — and only the settled type knows it.
            _ => match phantom_debug_argument(ty) {
                Some(argument) => {
                    lines.push(format!("{pad}f.write_str(\"PhantomData<\");"));
                    lines.push(format!("{pad}f.write_str(::core::any::type_name::<{argument}>());"));
                    lines.push(format!("{pad}f.write_str(\">\");"));
                }
                // A named type's own `Debug` under `{:#?}` is the pretty one: rustc
                // reaches it through the trait, which keeps the flag the parent
                // argument set. A format string of our own would clear it, so the
                // leaf asks first and writes the placeholder that matches.
                None => lines.push(format!("{pad}if {pretty} {{ write!(f, \"{{:#?}}\", {place}); }} else {{ write!(f, \"{{:?}}\", {place}); }}")),
            },
        },
    }
    Ok(())
}

/// `impl Default for E`: the variant `#[default]` marks, by its own path.
///
/// The mark is the whole answer — rustc reads no field of the default variant and
/// asks for none — so the rules here are the two rustc applies to the mark itself:
/// exactly one variant carries it, and that variant is a unit one.
fn enum_default_impl(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut marked: Option<&VariantTree> = None;
    for variant in &enumeration.variants {
        if !variant.default {
            continue;
        }
        if let Some(first) = marked {
            return Err(Refusal::new(
                Code::DEFAULT_VARIANT_MISPLACED,
                format!(
                    "multiple declared defaults: `{}` and `{}` both carry `#[default]`, and `{}` needs exactly one",
                    first.name, variant.name, enumeration.name
                ),
            ));
        }
        marked = Some(variant);
    }
    let Some(variant) = marked else {
        return Err(Refusal::new(
            Code::NO_DEFAULT_VARIANT,
            format!(
                "`#[derive(Default)]` on enum with no `#[default]`: `{}` needs a unit variant marked with `#[default]`",
                enumeration.name
            ),
        ));
    };
    if variant.style != FieldsStyle::Unit || !variant.fields.is_empty() {
        return Err(Refusal::new(
            Code::DEFAULT_VARIANT_MISPLACED,
            format!(
                "the `#[default]` attribute may only be used on unit enum variants, and `{}::{}` has fields",
                enumeration.name, variant.name
            ),
        ));
    }
    // The path is the *bare* enum name: `self_ty` carries the argument list for
    // the impl header, and `Maybe<T>::Nothing` in an expression is what let a
    // generic enum's default answer with `BUSTY001: comparison operators cannot be
    // chained`. rustc resolves the variant through the enum's own name and infers
    // the arguments from the impl's return type, which is the same spelling here.
    Ok(format!(
        "impl{generics} Default for {self_ty} {{\n    fn default() -> {self_ty} {{\n        {}::{}\n    }}\n}}\n",
        enumeration.name, variant.name
    ))
}

/// `impl Default for S`: each field's zero value, in declaration order.
fn default_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Default")?;
    if let Shape::Enum(enumeration) = shape {
        return enum_default_impl(enumeration, &generics, &self_ty);
    }
    let exprs = map_fields(shape, |field| default_of(shape, field))?;
    let body = struct_literal(shape, &exprs)?;
    Ok(format!(
        "impl{generics} Default for {self_ty} {{\n    fn default() -> {self_ty} {{\n        {body}\n    }}\n}}\n"
    ))
}

/// One field's default, by the type the source wrote.
fn default_of(shape: &Shape, field: &FieldTree) -> Result<String, Refusal> {
    let unsupported = |what: &str| {
        Refusal::not_built(format!(
            "a `#[derive(Default)]` on `{}` with a field of type {}: this build has no default {what}",
            shape.name(),
            describe(&field.ty)
        ))
    };
    match &field.ty {
        TySrc::Int(_) => Ok("0".to_owned()),
        TySrc::Float(_) => Ok("0.0".to_owned()),
        TySrc::Bool => Ok("false".to_owned()),
        TySrc::Char => Ok("'\\0'".to_owned()),
        TySrc::Unit => Ok("()".to_owned()),
        TySrc::Ref { of, .. } if matches!(**of, TySrc::Str) => Ok("\"\"".to_owned()),
        TySrc::App { name, .. } if name == "String" => Ok("String::new()".to_owned()),
        TySrc::App { name, .. } if name == "Vec" => Ok("Vec::new()".to_owned()),
        // `None` is the empty tag, and the type it is empty of comes from the
        // field it initialises: no path names it.
        TySrc::App { name, .. } if name == "Option" => Ok("None".to_owned()),
        TySrc::App { name, args } if name == "Box" => match args.first() {
            Some(inner) => default_literal(inner).map(|value| format!("Box::new({value})")),
            None => Err(unsupported("value for an unparameterised `Box`")),
        },
        // An array's default is its element's, repeated — `[0; CAP]` in
        // anstyle's `DisplayBuffer`, whose length is a module const the repeat
        // spelling names exactly as the field type did. The repeat copies the
        // one default value, so only a copied element's default is written.
        TySrc::Array { elem, len } => match copied(elem) {
            true => default_literal(elem).map(|value| format!("[{value}; {}]", len.describe())),
            false => Err(unsupported(&format!("value for {}", describe(&field.ty)))),
        },
        // `String` and `Vec` are types the compiler owns, so their default is a
        // constructor this build recognises rather than a path a type answers.
        _ if is_string(&field.ty) => Ok("String::new()".to_owned()),
        _ if is_vec(&field.ty) => Ok("Vec::new()".to_owned()),
        // A type applied to arguments (`FlatMap<AnyValueId, AnyValue>`) is the
        // field's own `Default` exactly as a bare name is: the elided arguments
        // come from the field's declared type, where the literal lands. rustc's
        // expansion asks for `Default::default()` and infers all of them.
        TySrc::Named(_) | TySrc::Path(_) | TySrc::App { .. } => Ok(format!("{}::default()", type_path(&field.ty))),
        other => Err(unsupported(&format!("value for {}", describe(other)))),
    }
}

/// A default for a type written inside a constructor, where no field bound can be
/// consulted.
fn default_literal(ty: &TySrc) -> Result<String, Refusal> {
    match ty {
        TySrc::Int(_) => Ok("0".to_owned()),
        TySrc::Float(_) => Ok("0.0".to_owned()),
        TySrc::Bool => Ok("false".to_owned()),
        TySrc::Char => Ok("'\\0'".to_owned()),
        TySrc::Tuple(elems) => {
            let mut parts = Vec::with_capacity(elems.len());
            for elem in elems {
                parts.push(default_literal(elem)?);
            }
            if parts.len() == 1 {
                Ok(format!("({},)", parts[0]))
            } else {
                Ok(format!("({})", parts.join(", ")))
            }
        }
        TySrc::Named(_) | TySrc::Path(_) => Ok(format!("{}::default()", type_path(ty))),
        other => Err(Refusal::not_built(format!(
            "a `#[derive(Default)]` on a `Box` of {}: this build has no default value for it",
            describe(other)
        ))),
    }
}

/// The path a type was written with, as an expression's prefix: a name applied
/// to arguments keeps the name and drops the arguments, which the enclosing
/// expression's own type supplies.
fn type_path(ty: &TySrc) -> String {
    match ty {
        TySrc::Named(name) => name.clone(),
        TySrc::Path(segments) => segments.join("::"),
        TySrc::App { name, .. } => name.clone(),
        _ => String::new(),
    }
}

/// `impl Hash for S`: each field mixed in declaration order, the tag first for an
/// enum. Equal values hash equal because the fields are what `Eq` compares, in the
/// same order.
fn hash_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Hash")?;
    let mut lines = Vec::new();
    let mut names = Names::default();
    match shape {
        Shape::Struct(_) => {
            for field in struct_fields(shape) {
                hash_value(shape.name(), &field.ty, &place("self", field), &mut lines, 2, &mut names)?;
            }
        }
        Shape::Union(_) => return Err(Refusal::not_built("a `#[derive(Hash)]` on a union")),
        Shape::Enum(enumeration) => {
            let mut arms = Vec::new();
            for (index, variant) in enumeration.variants.iter().enumerate() {
                let mut binds = Vec::new();
                for field in &variant.fields {
                    binds.push(format!("v{}", field.index));
                }
                let pattern = variant_pattern(&enumeration.name, variant, &binds);
                let mut arm = vec![format!("                state.write_u64({index});")];
                for field in &variant.fields {
                    hash_value(
                        &enumeration.name,
                        &field.ty,
                        &payload_place(&field.ty, &format!("v{}", field.index)),
                        &mut arm,
                        4,
                        &mut names,
                    )?;
                }
                arms.push(format!("            {pattern} => {{\n{}\n            }}", arm.join("\n")));
            }
            lines.push(format!("        match self {{\n{}\n        }}", arms.join("\n")));
        }
    }
    Ok(format!(
        "impl{generics} Hash for {self_ty} {{\n    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {{\n{}\n    }}\n}}\n",
        lines.join("\n")
    ))
}

/// One value's contribution to the hash, by the type the source wrote.
///
/// A container mixes its length and then its elements, which is how rustc's
/// `Hash` for a slice and a vector keep `[1]` and `[1, 0]` apart, and an `Option`
/// mixes a tag — `None` before `Some` — and then its payload.
fn hash_value(
    holder: &str,
    ty: &TySrc,
    value: &str,
    lines: &mut Vec<String>,
    depth: usize,
    names: &mut Names,
) -> Result<(), Refusal> {
    let pad = " ".repeat(depth * 4);
    if let Some(container) = container_of(ty) {
        let inner = container.inner();
        match container {
            Container::Vec(_) | Container::Array(..) => {
                lines.push(format!("{pad}state.write_u64({value}.len() as u64);"));
                let item = names.next("item");
                if is_text(inner) {
                    // A text element is hashed through the element's own place:
                    // the chain's item would be a `String` read out of a borrowed
                    // sequence, which this build refuses, and `as_str` on a read
                    // that is not a place is refused by name.
                    let index = names.next("i");
                    lines.push(format!("{pad}let mut {index}: usize = 0;"));
                    lines.push(format!("{pad}while {index} < {value}.len() {{"));
                    lines.push(format!("{pad}    let {item} = &{value}[{index}];"));
                    lines.push(format!("{pad}    {item}.as_str().hash(&mut *state);"));
                    lines.push(format!("{pad}    {index} = {index} + 1;"));
                    lines.push(format!("{pad}}}"));
                } else {
                    lines.push(format!("{pad}for {item} in {value}.iter() {{"));
                    hash_value(holder, inner, &item, lines, depth + 1, names)?;
                    lines.push(format!("{pad}}}"));
                }
            }
            Container::Option(_) => {
                let item = names.next("item");
                let item_ref = names.next("r");
                lines.push(format!("{pad}let {item_ref} = &{value};"));
                lines.push(format!("{pad}match {item_ref} {{"));
                lines.push(format!("{pad}    Some({item}) => {{ state.write_u64(1);"));
                hash_value(holder, inner, &item, lines, depth + 2, names)?;
                lines.push(format!("{pad}    }}"));
                lines.push(format!("{pad}    None => {{ state.write_u64(0); }}"));
                lines.push(format!("{pad}}}"));
            }
            Container::Boxed(_) => {
                hash_value(holder, inner, &format!("(*{value})"), lines, depth, names)?;
            }
        }
        return Ok(());
    }
    // A tuple mixes each element in turn and nothing between them — rustc's
    // `Hash` for a tuple, whose fields are hashed in declaration order with no
    // length or separator of its own.
    if let TySrc::Tuple(elements) = ty {
        for (index, element) in elements.iter().enumerate() {
            hash_value(holder, element, &format!("{value}.{index}"), lines, depth, names)?;
        }
        return Ok(());
    }
    // A reference hashes the value it points at — `Hash for &A` forwards to
    // `A`'s — which the dereference place writes without moving anything.
    // (`&str` stays on its own leaf below: `write_str` is `str`'s hash.)
    if let TySrc::Ref { of, .. } = ty {
        if !matches!(**of, TySrc::Str) {
            // A named pointee hashes through the reference itself: a method
            // receiver that is a dereference (`(*self.inner).hash(..)`) is a
            // read through a reference, which this build refuses by name,
            // while the reference's own method call reaches the pointee's
            // `Hash` by autoderef — rustc's `Hash for &A` forwarding.
            if matches!(&**of, TySrc::Named(_) | TySrc::Path(_) | TySrc::App { .. }) && !is_string(of) && !is_vec(of) {
                lines.push(format!("{pad}{value}.hash(&mut *state);"));
                return Ok(());
            }
            return hash_value(holder, of, &format!("(*{value})"), lines, depth, names);
        }
    }
    let unsupported = || {
        Refusal::not_built(format!(
            "a `#[derive(Hash)]` on `{holder}` with a field of type {}: this build hashes an integer, a `char`, a `bool`, a `&str`, a `String` and a type with its own `Hash` impl",
            describe(ty)
        ))
    };
    // A named type applied to arguments — serde_json's `Map<String, Value>` in a
    // `Value`'s variant — is a leaf like any named type: the source names the
    // type and its own `Hash` impl mixes it, which is the call rustc's derive
    // makes for a field of any type. The containers above are the types this
    // build steps into; everything else is the field's own impl's question.
    //
    // Each leaf mixes through its own `Hash`: a `u8` writes one byte and a `u64`
    // eight, a `bool` one, a `char` four, a `&str` its bytes and then `0xff` —
    // the bytes rustc's derive writes, so a printed hash is the same number under
    // both compilers. The sink is handed on as `&mut *state`, rustc's own
    // reborrow: a call that moved the impl's `state` instead left the next field
    // reading a moved value (`E0382 borrow of moved value: state`), which is the
    // field after a table's hash.
    let leaf = matches!(ty, TySrc::Int(_) | TySrc::Char | TySrc::Bool | TySrc::Named(_) | TySrc::Path(_))
        || matches!(ty, TySrc::App { .. })
        || matches!(ty, TySrc::Ref { of, .. } if matches!(**of, TySrc::Str))
        || is_string(ty);
    if !leaf {
        return Err(unsupported());
    }
    lines.push(format!("{pad}{value}.hash(&mut *state);"));
    Ok(())
}
