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
//!   does.
//! - **A shape this build cannot honour is refused by name**, with the code rustc
//!   uses when rustc refuses it too (`E0204` for a field that is not `Copy`,
//!   `E0277` for one that is not `Eq`) and `BUSTY002` when rustc would accept the
//!   program and this build will not generate an impl it cannot compile. A
//!   plausible-looking wrong impl is the one outcome neither rule allows.
//!
//! What is *not* here is reported by [`registry`], so the refusal a crate meets
//! names the derive and the reason rather than the absence of a proc-macro crate.

use busty_diag::Code;
use busty_syntax::{Derive, EnumTree, FieldTree, FieldsStyle, GenericsTree, StructTree, TySrc};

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
}

impl Shape<'_> {
    fn name(&self) -> &str {
        match self {
            Shape::Struct(structure) => &structure.name,
            Shape::Enum(enumeration) => &enumeration.name,
        }
    }

    fn generics(&self) -> &GenericsTree {
        match self {
            Shape::Struct(structure) => &structure.generics,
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
    // The obligations rustc's derives carry between them, checked before any
    // impl is written so the refusal names the derive the source actually wrote.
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
            Builtin::Eq if !requested.contains(&Builtin::PartialEq) => {
                return Err((Builtin::Eq, Refusal::new(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    format!(
                        "can't compare `{}` with `{}`: `Eq` requires `PartialEq`, and this `#[derive(Eq)]` does not derive it",
                        shape.name(),
                        shape.name()
                    ),
                )));
            }
            Builtin::Ord if !(requested.contains(&Builtin::PartialOrd) && requested.contains(&Builtin::Eq)) => {
                return Err((Builtin::Ord, Refusal::new(
                    Code::TRAIT_NOT_IMPLEMENTED,
                    format!(
                        "can't compare `{}` with `{}`: `Ord` requires `PartialOrd` and `Eq`, and this `#[derive(Ord)]` does not derive them",
                        shape.name(),
                        shape.name()
                    ),
                )));
            }
            _ => {}
        }
    }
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
    Ok(source)
}

/// The impl header's generic parameters, and the type written after `for`.
///
/// A type parameter is a type this build cannot operate through: a method call on
/// a bound names a trait the build does not declare for the derives, which is
/// rustc's `E0599` inside the impl rather than the shape of a wrong answer. Such a
/// type is refused beside the derive that met it, by name.
fn generics_of(shape: &Shape, trait_name: &str) -> Result<(String, String), Refusal> {
    let generics = shape.generics();
    if let Some(text) = &generics.unsupported {
        return Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on a type with {text}: this build refuses the type itself by name"
        )));
    }
    if !generics.params.is_empty() {
        let names: Vec<&str> = generics.params.iter().map(|param| param.name.as_str()).collect();
        return Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on a type with a generic parameter (`{}`): this build does not carry a bound on a builtin trait through a method call, so the impl would not compile — refused rather than written",
            names.join("`, `")
        )));
    }
    Ok((String::new(), shape.name().to_owned()))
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
        TySrc::Slice { mutable: false, .. } => true,
        TySrc::Ptr { .. } => true,
        TySrc::Fn { .. } => true,
        TySrc::Array { elem, .. } => copied(elem),
        _ => false,
    }
}

/// Whether `{:?}` on this type is an answer this build's formatter writes. The
/// leaves are integers, `bool`, `char`, a `&str`, this build's `String` and a type
/// with its own `Debug` impl; a `Vec`, an `Option` and a `Box` are not among them,
/// and a derive over one would be an impl that does not compile.
fn debuggable(ty: &TySrc) -> bool {
    match ty {
        TySrc::Unit | TySrc::Int(_) | TySrc::Float(_) | TySrc::Bool | TySrc::Char | TySrc::Str => true,
        // A reference is printed as the value it points at, which this build
        // prints for a `&str` (quoted and escaped) and for a reference to a type
        // that has a `Debug` impl of its own.
        TySrc::Ref { .. } => true,
        TySrc::Slice { .. } => false,
        TySrc::Ptr { .. } | TySrc::Fn { .. } | TySrc::Array { .. } => false,
        TySrc::Named(_) | TySrc::Path(_) => true,
        TySrc::App { name, .. } => matches!(name.as_str(), "String"),
        // A trait object is written through its vtable, and the floor's formatter
        // has no `Debug` entry point to dispatch: refused by name rather than
        // written as an impl the `{:?}` cannot reach.
        TySrc::Dyn(_) => false,
        // A projection is a type this build knows nothing about until an
        // instantiation names its binding, and a derive is written once.
        TySrc::Qualified { .. } => false,
        TySrc::Unsupported(_) => false,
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

/// A field's type as a diagnostic names it: the source's own spelling, quoted,
/// without the "the type" the long form carries.
fn describe(ty: &TySrc) -> String {
    ty.describe().replace("the type ", "")
}

fn struct_fields<'a>(shape: &'a Shape<'_>) -> Vec<&'a FieldTree> {
    match shape {
        Shape::Struct(structure) => structure.fields.iter().collect(),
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
fn clone_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Clone")?;
    if let Shape::Enum(enumeration) = shape {
        return clone_enum(enumeration, &generics, &self_ty);
    }
    let exprs = map_fields(shape, |field| {
        let place = place("self", field);
        if copied(&field.ty) || is_string(&field.ty) {
            return Ok(match is_string(&field.ty) {
                true => format!("String::from({place}.as_str())"),
                false => place,
            });
        }
        if is_vec(&field.ty) {
            return Err(Refusal::not_built(format!(
                "a `#[derive(Clone)]` on a field of type {}: this build clones a `String`'s bytes and a scalar's value, and has no element-wise copy for a `Vec` yet",
                describe(&field.ty)
            )));
        }
        // A field whose clone is a method call there is nothing to resolve: `Option`
        // and `Box` are types the compiler owns and answers no `clone` through, and
        // an array of a type this build cannot copy has no element-wise copy either.
        // Refused by name where the derive is written, rather than written as an
        // impl that fails to compile at the call site.
        let unbuilt = |what: &str| {
            Refusal::not_built(format!(
                "a `#[derive(Clone)]` on a field of type {}: this build clones a `String`'s bytes and a scalar's value, and has no clone of {what} yet",
                describe(&field.ty)
            ))
        };
        match &field.ty {
            TySrc::App { name, .. } if name == "Option" => Err(unbuilt("an `Option`")),
            TySrc::App { name, .. } if name == "Box" => Err(unbuilt("a `Box`")),
            // The element's *spelling* is what this derive reads: an in-crate struct
            // that implements `Copy` is still refused here, because `[E; 2].clone()`
            // resolves no method in this build even hand-written.
            TySrc::Array { elem, .. } if !copied(elem) => Err(Refusal::not_built(format!(
                "a `#[derive(Clone)]` on a field of type {}: this build clones a `String`'s bytes and a scalar's value, and an array of an element it does not spell as one of those has no element-wise clone even when the element's type implements `Copy`",
                describe(&field.ty)
            ))),
            TySrc::Unsupported(text) => Err(Refusal::not_built(format!("a `#[derive(Clone)]` on a field of type {text}"))),
            _ => Ok(format!("{place}.clone()")),
        }
    })?;
    let body = struct_literal(shape, &exprs)?;
    Ok(format!(
        "impl{generics} Clone for {self_ty} {{\n    fn clone(&self) -> {self_ty} {{\n        {body}\n    }}\n}}\n"
    ))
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

fn clone_binding(ty: &TySrc, bind: &str, variant: &busty_syntax::VariantTree) -> Result<String, Refusal> {
    if copied(ty) {
        return Ok(bind.to_owned());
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

/// `impl PartialEq for S { fn eq(&self, other: &S) -> bool { … } }`: field
/// conjunction in declaration order, and for an enum the variant pair first.
fn partial_eq_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "PartialEq")?;
    if let Shape::Enum(enumeration) = shape {
        return eq_enum(enumeration, &generics, &self_ty);
    }
    let exprs = map_fields(shape, |field| {
        comparable(shape, field, "PartialEq")?;
        Ok(format!("{} == {}", place("self", field), place("other", field)))
    })?;
    let body = match exprs.is_empty() {
        true => "true".to_owned(),
        false => exprs.join(" && "),
    };
    Ok(format!(
        "impl{generics} PartialEq for {self_ty} {{\n    fn eq(&self, other: &{self_ty}) -> bool {{\n        {body}\n    }}\n}}\n"
    ))
}

/// Whether `==` on this field's type is an answer this build computes. A
/// comparison it does not compute would be a compile error inside the impl, so the
/// derive refuses the field first, naming it.
fn comparable(shape: &Shape, field: &FieldTree, trait_name: &str) -> Result<(), Refusal> {
    match &field.ty {
        _ if is_string(&field.ty) || is_vec(&field.ty) => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{}` with a field of type {}: this build compares integers, `bool`, `char`, `&str` and types with their own `{trait_name}` impl, and has none for this one yet",
            shape.name(),
            describe(&field.ty)
        ))),
        TySrc::Unsupported(text) => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{}` with a field of type {text}",
            shape.name()
        ))),
        _ => Ok(()),
    }
}

fn eq_enum(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut arms = Vec::new();
    for variant in &enumeration.variants {
        let mut left = Vec::new();
        let mut right = Vec::new();
        let mut compares = Vec::new();
        for field in &variant.fields {
            if !copied(&field.ty) {
                return Err(Refusal::not_built(format!(
                    "a `#[derive(PartialEq)]` on enum `{}` with a payload of type {} in `{}`: this build binds a payload through a reference by copying it, so only a copied type can be compared there",
                    enumeration.name,
                    describe(&field.ty),
                    variant.name
                )));
            }
            left.push(format!("a{}", field.index));
            right.push(format!("b{}", field.index));
            compares.push(format!("a{} == b{}", field.index, field.index));
        }
        let pattern = variant_pattern(&enumeration.name, variant, &left);
        let equality = match compares.is_empty() {
            true => "true".to_owned(),
            false => compares.join(" && "),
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
/// float is the one field that is not, which is rustc's own `E0277`.
fn eq_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Eq")?;
    let check = |field: &FieldTree| -> Result<(), Refusal> {
        match &field.ty {
            TySrc::Float(float) => Err(Refusal::new(
                Code::TRAIT_NOT_IMPLEMENTED,
                format!(
                    "the trait bound `{}: Eq` is not satisfied: `{}` is a float, and a float is only `PartialEq` — field `{}` of `{}`",
                    float.name(),
                    float.name(),
                    field.describe(),
                    shape.name()
                ),
            )),
            _ => Ok(()),
        }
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
    }
    Ok(format!("impl{generics} Eq for {self_ty} {{}}\n"))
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
    for field in struct_fields(shape) {
        ordered(shape, field, "Ord")?;
        let left = place("self", field);
        let right = place("other", field);
        lines.push(format!("        if {left} < {right} {{ return core::cmp::Ordering::Less; }}"));
        lines.push(format!("        if {right} < {left} {{ return core::cmp::Ordering::Greater; }}"));
    }
    let body = match lines.is_empty() {
        true => "        core::cmp::Ordering::Equal".to_owned(),
        false => format!("{}\n        core::cmp::Ordering::Equal", lines.join("\n")),
    };
    Ok(format!(
        "impl{generics} Ord for {self_ty} {{\n    fn cmp(&self, other: &{self_ty}) -> core::cmp::Ordering {{\n{body}\n    }}\n}}\n"
    ))
}

/// Whether `<` on this field decides an order this build computes. A float has no
/// `Ord` — rustc's own `E0277` — and a field this build has no order for is
/// refused by name rather than compared as if it had one.
fn ordered(shape: &Shape, field: &FieldTree, trait_name: &str) -> Result<(), Refusal> {
    match &field.ty {
        TySrc::Float(float) => Err(Refusal::new(
            Code::TRAIT_NOT_IMPLEMENTED,
            format!(
                "the trait bound `{}: Ord` is not satisfied: `{}` has no total order (`NaN`), so `{}` cannot derive `{trait_name}` with field `{}`",
                float.name(),
                float.name(),
                shape.name(),
                field.describe()
            ),
        )),
        _ if is_string(&field.ty) || is_vec(&field.ty) => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{}` with a field of type {}: this build orders integers, `bool`, `char`, `&str` and types with their own `{trait_name}` impl, and has none for this one yet",
            shape.name(),
            describe(&field.ty)
        ))),
        TySrc::Ptr { .. } | TySrc::Ref { .. } | TySrc::Fn { .. } | TySrc::Array { .. } => {
            Err(Refusal::not_built(format!(
                "a `#[derive({trait_name})]` on `{}` with a field of type {}",
                shape.name(),
                describe(&field.ty)
            )))
        }
        TySrc::Unsupported(text) => Err(Refusal::not_built(format!(
            "a `#[derive({trait_name})]` on `{}` with a field of type {text}",
            shape.name()
        ))),
        _ => Ok(()),
    }
}

fn ord_enum(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut arms = Vec::new();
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
            if !copied(&field.ty) {
                return Err(Refusal::not_built(format!(
                    "a `#[derive(Ord)]` on enum `{}` with a payload of type {} in `{}`: this build binds a payload through a reference by copying it, so only a copied type can be ordered there",
                    enumeration.name,
                    describe(&field.ty),
                    variant.name
                )));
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
                    let mut lines = Vec::new();
                    for b in 0..binds.len() {
                        lines.push(format!("if a{b} < b{b} {{ return core::cmp::Ordering::Less; }}"));
                        lines.push(format!("if b{b} < a{b} {{ return core::cmp::Ordering::Greater; }}"));
                    }
                    match lines.is_empty() {
                        true => "core::cmp::Ordering::Equal".to_owned(),
                        false => format!("{{ {} core::cmp::Ordering::Equal }}", lines.join(" ")),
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
    if let Shape::Struct(_) = shape {
        for field in struct_fields(shape) {
            match &field.ty {
                TySrc::Float(float) => {
                    return Err(Refusal::not_built(format!(
                        "a `#[derive(PartialOrd)]` on `{}` with a field of type `{}`: rustc's `partial_cmp` answers nothing for a `NaN` pair, and this build's `PartialOrd` — `lt`/`le`/`gt`/`ge`, with no `Option<Ordering>` to answer in — would answer `Equal`. Refused rather than answered wrongly",
                        shape.name(),
                        float.name()
                    )));
                }
                _ => ordered(shape, field, "PartialOrd")?,
            }
            let left = place("self", field);
            let right = place("other", field);
            lines.push(format!("        if {left} < {right} {{ return true; }}"));
            lines.push(format!("        if {right} < {left} {{ return false; }}"));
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

fn partial_ord_enum(enumeration: &EnumTree, generics: &str, self_ty: &str) -> Result<String, Refusal> {
    let mut arms = Vec::new();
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
            if !copied(&field.ty) {
                return Err(Refusal::not_built(format!(
                    "a `#[derive(PartialOrd)]` on enum `{}` with a payload of type {} in `{}`: this build binds a payload through a reference by copying it, so only a copied type can be ordered there",
                    enumeration.name,
                    describe(&field.ty),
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
                    let mut lines = Vec::new();
                    for b in 0..binds.len() {
                        lines.push(format!("if a{b} < b{b} {{ return true; }}"));
                        lines.push(format!("if b{b} < a{b} {{ return false; }}"));
                    }
                    match lines.is_empty() {
                        true => "false".to_owned(),
                        false => format!("{{ {} false }}", lines.join(" ")),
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
    match shape {
        Shape::Struct(structure) => {
            for field in &structure.fields {
                if !debuggable(&field.ty) {
                    return Err(Refusal::not_built(format!(
                        "a `#[derive(Debug)]` on `{}` with a field of type {}: this build's `{{:?}}` writes an integer, a `bool`, a `char`, a `&str`, a `String` and a type with its own `Debug` impl, and has no leaf for this one",
                        structure.name,
                        describe(&field.ty)
                    )));
                }
            }
            lines.push(format!("        f.write_str({:?});", structure.name));
            if !structure.fields.is_empty() {
                let format = field_format(structure.style, structure.fields.iter());
                let args: Vec<String> = structure.fields.iter().map(|field| place("self", field)).collect();
                lines.push(format!("        write!(f, {:?}, {});", format.0, args.join(", ")));
            }
        }
        Shape::Enum(enumeration) => {
            let mut arms = Vec::new();
            for variant in &enumeration.variants {
                let mut binds = Vec::new();
                for field in &variant.fields {
                    if !copied(&field.ty) {
                        return Err(Refusal::not_built(format!(
                            "a `#[derive(Debug)]` on enum `{}` with a payload of type {} in `{}`: this build binds a payload through a reference by copying it, so only a copied type (a number, a `bool`, a `char`, a reference or a raw pointer) can be printed there",
                            enumeration.name,
                            describe(&field.ty),
                            variant.name
                        )));
                    }
                    binds.push(format!("v{}", field.index));
                }
                let pattern = variant_pattern(&enumeration.name, variant, &binds);
                let mut arm = vec![format!("                f.write_str({:?});", variant.name)];
                if !variant.fields.is_empty() {
                    let (format, _) = field_format(variant.style, variant.fields.iter());
                    arm.push(format!("                write!(f, {format:?}, {});", binds.join(", ")));
                }
                arms.push(format!("            {pattern} => {{\n{}\n            }}", arm.join("\n")));
            }
            lines.push(format!("        match self {{\n{}\n        }}", arms.join("\n")));
        }
    }
    Ok(lines.join("\n"))
}

/// The format string for one field list, with the literal braces doubled and one
/// `{:?}` per field in declaration order. The pieces are escaped as they are
/// written, so a field's own `{:?}` is never escaped with the text around it.
fn field_format<'a>(style: FieldsStyle, fields: impl Iterator<Item = &'a FieldTree> + Clone) -> (String, usize) {
    let mut format = String::new();
    match style {
        FieldsStyle::Named => format.push_str(" {{ "),
        _ => format.push('('),
    }
    let mut count = 0;
    for field in fields {
        if count > 0 {
            format.push_str(", ");
        }
        if style == FieldsStyle::Named {
            format.push_str(&field.describe());
            format.push_str(": ");
        }
        format.push_str("{:?}");
        count += 1;
    }
    match style {
        FieldsStyle::Named => format.push_str(" }}"),
        _ => format.push(')'),
    }
    (format, count)
}

/// `impl Default for S`: each field's zero value, in declaration order.
fn default_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Default")?;
    if let Shape::Enum(enumeration) = shape {
        // rustc refuses the same program: which variant is the empty one is what
        // `#[default]` says, and a `#[derive(Default)]` without it is its E0665.
        return Err(Refusal::new(
            Code::NO_DEFAULT_VARIANT,
            format!(
                "`#[derive(Default)]` on enum `{}` with no `#[default]`: which variant is the empty one is what `#[default]` says, and this build reads no variant attribute",
                enumeration.name
            ),
        ));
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
        // `String` and `Vec` are types the compiler owns, so their default is a
        // constructor this build recognises rather than a path a type answers.
        _ if is_string(&field.ty) => Ok("String::new()".to_owned()),
        _ if is_vec(&field.ty) => Ok("Vec::new()".to_owned()),
        TySrc::Named(_) | TySrc::Path(_) => Ok(format!("{}::default()", type_path(&field.ty))),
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
        TySrc::Named(_) | TySrc::Path(_) => Ok(format!("{}::default()", type_path(ty))),
        other => Err(Refusal::not_built(format!(
            "a `#[derive(Default)]` on a `Box` of {}: this build has no default value for it",
            describe(other)
        ))),
    }
}

/// The path a type was written with, as an expression's prefix.
fn type_path(ty: &TySrc) -> String {
    match ty {
        TySrc::Named(name) => name.clone(),
        TySrc::Path(segments) => segments.join("::"),
        _ => String::new(),
    }
}

/// `impl Hash for S`: each field mixed in declaration order, the tag first for an
/// enum. Equal values hash equal because the fields are what `Eq` compares, in the
/// same order.
fn hash_impl(shape: &Shape) -> Result<String, Refusal> {
    let (generics, self_ty) = generics_of(shape, "Hash")?;
    let mut lines = Vec::new();
    match shape {
        Shape::Struct(_) => {
            for field in struct_fields(shape) {
                lines.extend(hash_field(shape, field, "self")?);
            }
        }
        Shape::Enum(enumeration) => {
            let mut arms = Vec::new();
            for (index, variant) in enumeration.variants.iter().enumerate() {
                let mut binds = Vec::new();
                for field in &variant.fields {
                    if !copied(&field.ty) {
                        return Err(Refusal::not_built(format!(
                            "a `#[derive(Hash)]` on enum `{}` with a payload of type {} in `{}`: this build binds a payload through a reference by copying it, so only a copied type can be hashed there",
                            enumeration.name,
                            describe(&field.ty),
                            variant.name
                        )));
                    }
                    binds.push(format!("v{}", field.index));
                }
                let pattern = variant_pattern(&enumeration.name, variant, &binds);
                let mut arm = vec![format!("                state.write_u64({index});")];
                for field in &variant.fields {
                    arm.extend(hash_value(shape, field, &format!("v{}", field.index))?);
                }
                arms.push(format!("            {pattern} => {{\n{}\n            }}", arm.join("\n")));
            }
            lines.push(format!("        match self {{\n{}\n        }}", arms.join("\n")));
        }
    }
    Ok(format!(
        "impl{generics} Hash for {self_ty} {{\n    fn hash(&self, state: &mut core::hash::Hasher) {{\n{}\n    }}\n}}\n",
        lines.join("\n")
    ))
}

fn hash_field(shape: &Shape, field: &FieldTree, receiver: &str) -> Result<Vec<String>, Refusal> {
    hash_value(shape, field, &place(receiver, field))
}

/// One value's contribution to the hash, by the type the source wrote.
fn hash_value(shape: &Shape, field: &FieldTree, value: &str) -> Result<Vec<String>, Refusal> {
    let unsupported = || {
        Refusal::not_built(format!(
            "a `#[derive(Hash)]` on `{}` with a field of type {}: this build hashes an integer, a `char`, a `bool`, a `&str`, a `String` and a type with its own `Hash` impl",
            shape.name(),
            describe(&field.ty)
        ))
    };
    match &field.ty {
        TySrc::Int(_) | TySrc::Char => Ok(vec![format!("state.write_u64({value} as u64);")]),
        TySrc::Bool => Ok(vec![format!(
            "if {value} {{ state.write_u64(1); }} else {{ state.write_u64(0); }}"
        )]),
        TySrc::Ref { of, .. } if matches!(**of, TySrc::Str) => Ok(vec![format!("state.write_str({value});")]),
        _ if is_string(&field.ty) => Ok(vec![format!("state.write_str({value}.as_str());")]),
        TySrc::Named(_) | TySrc::Path(_) => Ok(vec![format!("{value}.hash(state);")]),
        _ => Err(unsupported()),
    }
}
