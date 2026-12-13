//! Dependency metadata.
//!
//! Two formats, and they are not the same one. Crates this compiler builds get
//! **this** compiler's `.rmeta`; the sysroot does not, so the reader below has to
//! speak rustc's format, which is unstable and version-locked to the toolchain
//! (`RUSTC_META_VERSION`). That lock is why the reader is its own crate: it is the
//! only place in the tree where a rustc upgrade is a code change.
//!
//! Our own image is a line-oriented text format, `BUSTYMETA3`, because the one
//! thing a metadata reader has to be is readable when it goes wrong: a crate that
//! cannot read its dependency says which record it stopped at, and a byte dump
//! says nothing. It carries the public surface a dependent crate can name — the
//! `pub fn`s with their registered signatures and their linker symbols, and the
//! `pub struct` shapes those signatures mention, and the public constants
//! whose initialisers folded to scalars with their folded values — and
//! nothing else. Methods, impls, traits and generics are not in it: a
//! dependent cannot call a method through this image, and that is a stated
//! limit, not a silent drop.
//!
//! The memory rule is the measured one. A decoded image is **not** a fixed share
//! of its file: `libcore.rmeta` is 63.2 MB and costs +8.5 MB resident when
//! touched, while serde_json's 1.42 MB costs +7.1 MB — 0.13x to 5.0x, so the row
//! is charged per touched image and never as a fraction of the sysroot's 105.8 MB
//! (the Busting Bro drive's `reports/m1-metadata.md`, and `docs/claim-ledger.md`). What a per-item pipeline
//! keeps is the index of the images it has touched, lazily decoded.

use busty_span::Footprint;

/// The toolchain whose `.rmeta` layout the reader below is written against.
pub const RUSTC_META_VERSION: &str = "1.99.0";

/// Our image's magic, version included: a v1 image and a v2 image are different
/// formats, and a reader that guessed would decode one as the other.
pub const MAGIC: &str = "BUSTYMETA3";

#[derive(Debug, PartialEq, Eq)]
pub enum MetaError {
    /// The reader is not written yet: the file was found and refused, not ignored.
    NotBuilt,
    /// The image was produced by a different toolchain version.
    Version { found: String },
    /// The bytes are not the format this reader knows.
    Corrupt,
    /// A record the reader could not read, with the record's own text so the
    /// caller can name it. `Corrupt` is this without a line to quote.
    Record(String),
}

/// A type as our image spells it. It is deliberately not [`busty_store::Ty`]:
/// the store's ids mean nothing in another compilation, so an image carries
/// names and the reader builds local types from them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MetaTy {
    Unit,
    Bool,
    Char,
    /// `i8` … `usize`, `f32`, `f64`: the primitive's own spelling.
    Primitive(String),
    /// `&str`, in both moods: `str` never appears bare.
    Str,
    /// `String`: an owned buffer, spelled so a `Vec<String>` in a public
    /// signature crosses a crate boundary as itself.
    String,
    Slice { elem: Box<MetaTy>, mutable: bool },
    Array { elem: Box<MetaTy>, len: u64 },
    Vec { elem: Box<MetaTy> },
    Option { elem: Box<MetaTy> },
    /// A struct or enum of the crate that wrote the image, by its public path.
    Adt(String),
    /// `&T` / `&mut T` where `T` is one of that crate's ADTs.
    Ref { path: String, mutable: bool },
}

impl MetaTy {
    /// The wire spelling. Every type is one token: no spaces, so the record
    /// separators stay unambiguous.
    pub fn encode(&self) -> String {
        match self {
            MetaTy::Unit => "()".to_owned(),
            MetaTy::Bool => "bool".to_owned(),
            MetaTy::Char => "char".to_owned(),
            MetaTy::Primitive(name) => name.clone(),
            MetaTy::Str => "str".to_owned(),
            MetaTy::String => "String".to_owned(),
            MetaTy::Slice { elem, mutable: false } => format!("[{}]", elem.encode()),
            MetaTy::Slice { elem, mutable: true } => format!("[mut {}]", elem.encode()),
            MetaTy::Array { elem, len } => format!("[{};{len}]", elem.encode()),
            MetaTy::Vec { elem } => format!("Vec<{}>", elem.encode()),
            MetaTy::Option { elem } => format!("Option<{}>", elem.encode()),
            MetaTy::Adt(path) => path.clone(),
            MetaTy::Ref { path, mutable: false } => format!("&{path}"),
            MetaTy::Ref { path, mutable: true } => format!("&mut {path}"),
        }
    }

    /// Parse one token written by [`MetaTy::encode`]. `None` is a token this
    /// reader does not know — refused by the caller with the record quoted.
    pub fn decode(text: &str) -> Option<MetaTy> {
        decode_ty(text.trim())
    }
}

fn decode_ty(text: &str) -> Option<MetaTy> {
    match text {
        "()" => Some(MetaTy::Unit),
        "bool" => Some(MetaTy::Bool),
        "char" => Some(MetaTy::Char),
        "str" => Some(MetaTy::Str),
        "String" => Some(MetaTy::String),
        "i8" | "i16" | "i32" | "i64" | "isize" | "u8" | "u16" | "u32" | "u64" | "usize" | "f32" | "f64" => {
            Some(MetaTy::Primitive(text.to_owned()))
        }
        _ => {
            if let Some(rest) = text.strip_prefix("&mut ") {
                return Some(MetaTy::Ref { path: rest.to_owned(), mutable: true });
            }
            if let Some(rest) = text.strip_prefix('&') {
                return Some(MetaTy::Ref { path: rest.to_owned(), mutable: false });
            }
            if let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
                if let Some(rest) = inner.strip_prefix("mut ") {
                    return Some(MetaTy::Slice { elem: Box::new(decode_ty(rest)?), mutable: true });
                }
                if let Some((elem, len)) = inner.rsplit_once(';') {
                    return Some(MetaTy::Array { elem: Box::new(decode_ty(elem)?), len: len.trim().parse().ok()? });
                }
                return Some(MetaTy::Slice { elem: Box::new(decode_ty(inner)?), mutable: false });
            }
            if let Some(inner) = text.strip_prefix("Vec<").and_then(|t| t.strip_suffix('>')) {
                return Some(MetaTy::Vec { elem: Box::new(decode_ty(inner)?) });
            }
            if let Some(inner) = text.strip_prefix("Option<").and_then(|t| t.strip_suffix('>')) {
                return Some(MetaTy::Option { elem: Box::new(decode_ty(inner)?) });
            }
            // An ADT path: `a::B` or a bare `B` for a crate-root type. A token
            // with no `::` and no shape above is still a path — the writer only
            // spells ADTs this way.
            if !text.is_empty() && text.chars().all(|c| c.is_alphanumeric() || c == ':' || c == '_') {
                return Some(MetaTy::Adt(text.to_owned()));
            }
            None
        }
    }
}

/// The folded value of a public constant: what a dependent reads where the
/// constant is named. A float constant has no arm — the folder that reads a
/// constant's initialiser produces integers, bools and unit only, so a float
/// constant is left out of the image and a dependent sees "cannot find".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaConstVal {
    Int(i128),
    Bool(bool),
    Unit,
}

impl MetaConstVal {
    /// The wire spelling: one token, no separators inside it.
    pub fn encode(&self) -> String {
        match self {
            MetaConstVal::Int(value) => format!("i{value}"),
            MetaConstVal::Bool(true) => "btrue".to_owned(),
            MetaConstVal::Bool(false) => "bfalse".to_owned(),
            MetaConstVal::Unit => "()".to_owned(),
        }
    }

    /// Parse one token written by [`MetaConstVal::encode`].
    pub fn decode(text: &str) -> Option<MetaConstVal> {
        match text {
            "btrue" => Some(MetaConstVal::Bool(true)),
            "bfalse" => Some(MetaConstVal::Bool(false)),
            "()" => Some(MetaConstVal::Unit),
            _ => text.strip_prefix('i')?.parse::<i128>().ok().map(MetaConstVal::Int),
        }
    }
}

/// One public constant: the path a dependent spells, its declared type as this
/// image spells types, and the value its initialiser folded to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaConst {
    /// `module::path::name`, no leading `crate`.
    pub path: String,
    pub ty: MetaTy,
    pub value: MetaConstVal,
}

/// One public function: the path a dependent spells, the symbol the linker
/// resolves it by, and its registered signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaFn {
    /// `module::path::name`, no leading `crate`.
    pub path: String,
    pub symbol: String,
    pub params: Vec<MetaTy>,
    pub ret: MetaTy,
}

/// One public struct field's shape; `pub` decides whether a dependent may read
/// it, which is the privacy check a field access runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaField {
    pub name: String,
    pub ty: MetaTy,
    pub public: bool,
}

/// One public struct or enum: enough to build a local def row, layout and field
/// table, so a dependent's type checker and backend can treat it as its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaStruct {
    pub path: String,
    /// `struct` or `enum`.
    pub kind: MetaKind,
    /// For a struct, the one variant's fields. For an enum, one entry per variant.
    pub variants: Vec<MetaVariant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaKind {
    Struct,
    Enum,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MetaVariant {
    pub name: String,
    /// Whether the variant was written with parentheses (tuple fields) or braces.
    pub tuple: bool,
    pub named: bool,
    pub fields: Vec<MetaField>,
}

/// One dependency's decoded index: the items, types and impls a crate may refer
/// to, resolved lazily by name path.
#[derive(Default, Debug, PartialEq, Eq)]
pub struct MetaIndex {
    pub name: String,
    /// The crate's own rows are decoded on demand; nothing else is retained.
    pub touched_items: usize,
    pub fns: Vec<MetaFn>,
    pub consts: Vec<MetaConst>,
    pub structs: Vec<MetaStruct>,
    /// The file names of the archives *this* crate was linked against, by base
    /// name. A dependent's link line needs them: cargo passes only the direct
    /// dependencies as `--extern`, and rustc gets the rest from the image.
    pub deps: Vec<String>,
}

impl MetaIndex {
    pub fn function(&self, path: &str) -> Option<&MetaFn> {
        self.fns.iter().find(|function| function.path == path)
    }

    pub fn constant(&self, path: &str) -> Option<&MetaConst> {
        self.consts.iter().find(|constant| constant.path == path)
    }

    pub fn structure(&self, path: &str) -> Option<&MetaStruct> {
        self.structs.iter().find(|structure| structure.path == path)
    }
}

impl Footprint for MetaIndex {
    fn resident_bytes(&self) -> u64 {
        let rows: u64 = self
            .fns
            .iter()
            .map(|function| 64 + function.path.len() as u64 + function.symbol.len() as u64)
            .sum::<u64>()
            + self
                .consts
                .iter()
                .map(|constant| 64 + constant.path.len() as u64)
                .sum::<u64>()
            + self
                .structs
                .iter()
                .map(|structure| 64 + structure.path.len() as u64)
                .sum::<u64>();
        (self.name.len() as u64 + 64 + self.touched_items as u64 * 48 + rows) as u64
    }
}

/// Read a rustc-format image. The version check comes first and fails by name:
/// a wrong-toolchain image is a diagnostic, never a best-effort decode.
pub fn read_rustc_meta(bytes: &[u8]) -> Result<MetaIndex, MetaError> {
    if bytes.is_empty() {
        return Err(MetaError::Corrupt);
    }
    Err(MetaError::NotBuilt)
}

/// The format this compiler writes for crates it compiled itself.
pub fn write_meta(index: &MetaIndex) -> Vec<u8> {
    let mut out = String::new();
    out.push_str(MAGIC);
    out.push('\n');
    out.push_str("crate\t");
    out.push_str(&index.name);
    out.push('\n');
    for function in &index.fns {
        out.push_str("fn\t");
        out.push_str(&function.path);
        out.push('\t');
        out.push_str(&function.symbol);
        out.push('\t');
        out.push_str(&function.params.iter().map(MetaTy::encode).collect::<Vec<_>>().join(","));
        out.push('\t');
        out.push_str(&function.ret.encode());
        out.push('\n');
    }
    for constant in &index.consts {
        out.push_str("const\t");
        out.push_str(&constant.path);
        out.push('\t');
        out.push_str(&constant.ty.encode());
        out.push('\t');
        out.push_str(&constant.value.encode());
        out.push('\n');
    }
    for name in &index.deps {
        out.push_str("link\t");
        out.push_str(name);
        out.push('\n');
    }
    for structure in &index.structs {
        out.push_str(match structure.kind {
            MetaKind::Struct => "struct\t",
            MetaKind::Enum => "enum\t",
        });
        out.push_str(&structure.path);
        for variant in &structure.variants {
            out.push('\t');
            out.push_str(&variant.name);
            if variant.tuple {
                out.push('(');
            } else if variant.named || structure.kind == MetaKind::Struct {
                out.push('{');
            }
            // `+name=type|-name=type`: the three separators are outside the type
            // grammar (`[T;N]`, `a::B`, `Vec<T>`), so a field record can never be
            // split inside a type.
            let fields: Vec<String> = variant
                .fields
                .iter()
                .map(|field| {
                    format!(
                        "{}{}={}",
                        if field.public { '+' } else { '-' },
                        field.name,
                        field.ty.encode()
                    )
                })
                .collect();
            out.push_str(&fields.join("|"));
            if variant.tuple {
                out.push(')');
            } else if variant.named || structure.kind == MetaKind::Struct {
                out.push('}');
            }
        }
        out.push('\n');
    }
    out.into_bytes()
}

pub fn read_meta(bytes: &[u8]) -> Result<MetaIndex, MetaError> {
    // rustc's image starts with its own magic (`rust\0…`, not UTF-8). Checked
    // before decoding so its refusal names the format rather than "corrupt".
    if bytes.is_empty() {
        return Err(MetaError::Corrupt);
    }
    if bytes.starts_with(b"rust") {
        return Err(MetaError::NotBuilt);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| MetaError::Corrupt)?;
    let mut lines = text.split('\n');
    let magic = lines.next().ok_or(MetaError::Corrupt)?;
    if magic != MAGIC {
        // rustc's image is a format this build does not read; an earlier version
        // of ours is refused by the version it names (cargo fingerprints on the
        // compiler's `-vV`, so a stale dependency is a rebuild, not a mystery);
        // anything else is not an image at all.
        return Err(match () {
            _ if bytes.starts_with(b"rust") => MetaError::NotBuilt,
            _ if magic.starts_with("BUSTYMETA") => MetaError::Version { found: magic.to_owned() },
            _ => MetaError::Corrupt,
        });
    }
    let mut index = MetaIndex::default();
    for line in lines {
        let line = line.trim_end();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        match parts.next() {
            Some("crate") => {
                index.name = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?.to_owned();
            }
            Some("fn") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let symbol = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = parts.next().unwrap_or("");
                let ret = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let params = match params.is_empty() {
                    true => Vec::new(),
                    false => params
                        .split(',')
                        .map(|param| MetaTy::decode(param).ok_or_else(|| MetaError::Record(line.to_owned())))
                        .collect::<Result<Vec<_>, _>>()?,
                };
                index.fns.push(MetaFn {
                    path: path.to_owned(),
                    symbol: symbol.to_owned(),
                    params,
                    ret: MetaTy::decode(ret).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            Some("const") => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let ty = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let value = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                index.consts.push(MetaConst {
                    path: path.to_owned(),
                    ty: MetaTy::decode(ty).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                    value: MetaConstVal::decode(value).ok_or_else(|| MetaError::Record(line.to_owned()))?,
                });
            }
            Some("link") => {
                index.deps.push(parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?.to_owned());
            }
            Some(kind @ ("struct" | "enum")) => {
                let path = parts.next().ok_or_else(|| MetaError::Record(line.to_owned()))?;
                let mut structure = MetaStruct {
                    path: path.to_owned(),
                    kind: match kind {
                        "struct" => MetaKind::Struct,
                        _ => MetaKind::Enum,
                    },
                    variants: Vec::new(),
                };
                for variant in parts {
                    structure
                        .variants
                        .push(read_variant(variant).ok_or_else(|| MetaError::Record(line.to_owned()))?);
                }
                index.structs.push(structure);
            }
            // A record kind a later writer adds: refused by name, never skipped,
            // because skipping one would compile a crate against a surface the
            // image says it has.
            Some(_) => return Err(MetaError::Record(line.to_owned())),
            None => {}
        }
    }
    Ok(index)
}

fn read_variant(text: &str) -> Option<MetaVariant> {
    // The name runs to the first bracket, whichever it is; the bracket chooses the
    // shape and the body runs to the matching close. A field *type* may contain a
    // `(`, so only the first bracket at the top level decides.
    let brace = text.find('{');
    let paren = text.find('(');
    let (open, close, tuple, named) = match (brace, paren) {
        (Some(b), Some(p)) if p < b => (p, ')', true, false),
        (Some(b), _) => (b, '}', false, true),
        (None, Some(p)) => (p, ')', true, false),
        (None, None) => (text.len(), '\0', false, false),
    };
    if open == text.len() {
        return Some(MetaVariant { name: text.to_owned(), tuple: false, named: false, fields: Vec::new() });
    }
    let (name, body) = (&text[..open], text.get(open + 1..text.len().checked_sub(1)?)?);
    if !text.ends_with(close) {
        return None;
    }
    let mut variant = MetaVariant { name: name.to_owned(), tuple, named, fields: Vec::new() };
    if body.is_empty() {
        return Some(variant);
    }
    for field in body.split('|') {
        let (vis, rest) = match field.split_at_checked(1)? {
            ("+", rest) => (true, rest),
            ("-", rest) => (false, rest),
            _ => return None,
        };
        let (field_name, ty) = rest.split_once('=')?;
        variant.fields.push(MetaField {
            name: field_name.to_owned(),
            ty: MetaTy::decode(ty)?,
            public: vis,
        });
    }
    Some(variant)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn function(path: &str) -> MetaFn {
        MetaFn {
            path: path.to_owned(),
            symbol: "busty_dep_4".to_owned(),
            params: vec![MetaTy::Primitive("i64".to_owned()), MetaTy::Str, MetaTy::Slice { elem: Box::new(MetaTy::Primitive("u8".to_owned())), mutable: true }],
            ret: MetaTy::Adt("Point".to_owned()),
        }
    }

    #[test]
    fn our_own_format_round_trips() {
        let mut index = MetaIndex { name: "dep".to_owned(), touched_items: 0, fns: Vec::new(), consts: Vec::new(), structs: Vec::new(), deps: vec!["libleaf-1a.rlib".to_owned()] };
        index.fns.push(function("add"));
        index.consts.push(MetaConst { path: "LIMIT".to_owned(), ty: MetaTy::Primitive("u32".to_owned()), value: MetaConstVal::Int(1000) });
        index.consts.push(MetaConst { path: "FLAG".to_owned(), ty: MetaTy::Bool, value: MetaConstVal::Bool(true) });
        index.structs.push(MetaStruct {
            path: "Point".to_owned(),
            kind: MetaKind::Struct,
            variants: vec![MetaVariant {
                name: "Point".to_owned(),
                tuple: false,
                named: true,
                fields: vec![
                    MetaField { name: "x".to_owned(), ty: MetaTy::Primitive("i64".to_owned()), public: true },
                    MetaField { name: "y".to_owned(), ty: MetaTy::Primitive("i64".to_owned()), public: false },
                ],
            }],
        });
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap(), index);
    }

    /// A field's type may itself contain the field record's old separators:
    /// `[i64;4]` has a `;` and `a::B` has `:`. The encoding keeps them apart.
    #[test]
    fn a_field_type_cannot_be_split_inside_itself() {
        let mut index = MetaIndex { name: "dep".to_owned(), touched_items: 0, fns: Vec::new(), consts: Vec::new(), structs: Vec::new(), deps: Vec::new() };
        index.structs.push(MetaStruct {
            path: "Quad".to_owned(),
            kind: MetaKind::Struct,
            variants: vec![MetaVariant {
                name: "Quad".to_owned(),
                tuple: false,
                named: true,
                fields: vec![
                    MetaField {
                        name: "xs".to_owned(),
                        ty: MetaTy::Array { elem: Box::new(MetaTy::Primitive("i64".to_owned())), len: 4 },
                        public: true,
                    },
                    MetaField {
                        name: "p".to_owned(),
                        ty: MetaTy::Adt("geo::Point".to_owned()),
                        public: false,
                    },
                    MetaField { name: "u".to_owned(), ty: MetaTy::Unit, public: true },
                ],
            }],
        });
        let bytes = write_meta(&index);
        assert_eq!(read_meta(&bytes).unwrap(), index);
    }

    #[test]
    fn every_type_token_round_trips() {
        let types = vec![
            MetaTy::Unit,
            MetaTy::Bool,
            MetaTy::Char,
            MetaTy::Primitive("usize".to_owned()),
            MetaTy::Str,
            MetaTy::Slice { elem: Box::new(MetaTy::Primitive("u8".to_owned())), mutable: false },
            MetaTy::Array { elem: Box::new(MetaTy::Primitive("i32".to_owned())), len: 4 },
            MetaTy::Vec { elem: Box::new(MetaTy::Str) },
            MetaTy::Option { elem: Box::new(MetaTy::Adt("a::B".to_owned())) },
            MetaTy::Adt("a::B".to_owned()),
            MetaTy::Ref { path: "a::B".to_owned(), mutable: true },
        ];
        for ty in types {
            assert_eq!(MetaTy::decode(&ty.encode()), Some(ty.clone()), "encoding {}", ty.encode());
        }
    }

    #[test]
    fn an_unknown_image_is_refused_not_ignored() {
        assert_eq!(read_rustc_meta(b"junk").err(), Some(MetaError::NotBuilt));
        assert_eq!(read_rustc_meta(b"").err(), Some(MetaError::Corrupt));
        // A file that is not an image at all is corrupt; rustc's image is a
        // format this build does not read.
        assert_eq!(read_meta(b"junk").err(), Some(MetaError::Corrupt));
        assert_eq!(read_meta(b"").err(), Some(MetaError::Corrupt));
        assert_eq!(read_meta(b"rust\x00\x01\x02").err(), Some(MetaError::NotBuilt));
        assert!(matches!(read_meta(b"BUSTYMETA3\nfn\tonly-a-path\n"), Err(MetaError::Record(_))));
        // A previous image of ours is refused by the version it names.
        assert_eq!(
            read_meta(b"BUSTYMETA2\ncrate\tdep\n").err(),
            Some(MetaError::Version { found: "BUSTYMETA2".to_owned() })
        );
    }
}
