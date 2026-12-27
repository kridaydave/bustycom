
//! Streaming LLVM-IR-text -> x86-64 lowering (Route B).
//! Reuses LlvmBackend::module_text semantics verbatim; this file only parses
//! that dialect and emits machine code. Slot-per-SSA-value: every %value and
//! every alloca gets a fixed [rbp-off] slot; computation in scratch regs
//! rax/rcx/rdx/rsi/rdi/r8/r9/r10/r11 + xmm0/1. No regalloc in v1.
use super::x64::*;
use super::elf64::*;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasherDefault, Hasher};

/// FxHash-style hasher (the rustc hash): rotate-xor-multiply over words.
/// Deterministic and far cheaper than SipHash for the short string keys
/// this backend hashes tens of millions of times per large crate.
#[derive(Clone, Default)]
pub struct FxHasher { hash: u64 }
const FX_SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;
impl FxHasher {
    #[inline]
    fn add(&mut self, word: u64) { self.hash = (self.hash.rotate_left(5) ^ word).wrapping_mul(FX_SEED); }
}
impl Hasher for FxHasher {
    #[inline]
    fn finish(&self) -> u64 { self.hash }
    #[inline]
    fn write(&mut self, mut bytes: &[u8]) {
        while bytes.len() >= 8 {
            self.add(u64::from_le_bytes(bytes[..8].try_into().unwrap()));
            bytes = &bytes[8..];
        }
        if bytes.len() >= 4 {
            self.add(u32::from_le_bytes(bytes[..4].try_into().unwrap()) as u64);
            bytes = &bytes[4..];
        }
        for &b in bytes { self.add(b as u64); }
    }
    #[inline]
    fn write_u8(&mut self, n: u8) { self.add(n as u64); }
    #[inline]
    fn write_u16(&mut self, n: u16) { self.add(n as u64); }
    #[inline]
    fn write_u32(&mut self, n: u32) { self.add(n as u64); }
    #[inline]
    fn write_u64(&mut self, n: u64) { self.add(n); }
    #[inline]
    fn write_usize(&mut self, n: usize) { self.add(n as u64); }
    #[inline]
    fn write_i8(&mut self, n: i8) { self.add(n as u64); }
    #[inline]
    fn write_i16(&mut self, n: i16) { self.add(n as u64); }
    #[inline]
    fn write_i32(&mut self, n: i32) { self.add(n as u64); }
    #[inline]
    fn write_i64(&mut self, n: i64) { self.add(n as u64); }
    #[inline]
    fn write_isize(&mut self, n: isize) { self.add(n as u64); }
}
pub type FxHashMap<K, V> = HashMap<K, V, BuildHasherDefault<FxHasher>>;
pub type FxHashSet<T> = HashSet<T, BuildHasherDefault<FxHasher>>;

#[derive(Clone, Debug, PartialEq)]
pub enum Ty {
    Void, I1, I8, I16, I32, I64, I128, Ptr, Float, Double,
    Named(String),
    Struct(Vec<Ty>),
    Array(u64, Box<Ty>),
    EmptyStruct, // {}  (unit member, 1 byte in LLVM layout? store layout: members() uses i8? see note)
}
impl Ty {
    pub fn is_float(&self) -> bool { matches!(self, Ty::Float | Ty::Double) }
    pub fn is_int(&self) -> bool { matches!(self, Ty::I1|Ty::I8|Ty::I16|Ty::I32|Ty::I64|Ty::I128) }
    pub fn bits(&self) -> u32 { match self { Ty::I1=>1, Ty::I8=>8, Ty::I16=>16, Ty::I32=>32, Ty::I64=>64, Ty::I128=>128, _=>0 } }
}

#[derive(Clone)]
pub struct Module {
    pub named: FxHashMap<String, Ty>,
    pub globals: Vec<Global>,
    pub declares: Vec<Declare>,
    pub defines: Vec<Define>,
}
#[derive(Clone, Debug)]
pub struct Global { pub name: String, pub linkage: String, pub kind: String, pub ty: Ty, pub init: Init }
#[derive(Clone, Debug)]
pub enum Init {
    Null,
    Zero,
    Int(u128, Ty),
    Str(Vec<u8>),
    PtrList(Vec<String>),
    External,
    /// `ptr @name`: one address, relocated at link time.
    Ptr(String),
    /// `{ <ty> <init>, … }`: a struct or enum constant, one member at a time, each
    /// placed at the offset its type lays out.
    Agg(Vec<(Ty, Init)>),
    /// `[<ty> <init>, …]`: an array constant, every element the same type.
    Arr(Ty, Vec<Init>),
    /// A table of 8-bit integers as its bytes. The text spells one out a member at
    /// a time and the object writes the same bytes one member at a time, so a
    /// table of ten thousand literals is ten thousand bytes here and not a node
    /// each.
    Bytes(Vec<u8>),
}
#[derive(Clone, Debug)]
pub struct Declare { pub ret: Ty, pub name: String, pub params: Vec<Ty>, pub variadic: bool, /// `declare ccc …`: the callee is another object's C function, called with SysV.
    pub c_abi: bool }
#[derive(Clone, Debug)]
pub struct Define { pub linkage: String, pub ret: Ty, pub name: String, pub params: Vec<(Ty,String)>, pub blocks: Vec<Block> }
#[derive(Clone, Debug)]
pub struct Block { pub label: String, pub instrs: Vec<Instr> }
#[derive(Clone, Debug)]
pub enum Instr {
    Alloca { dest: String, ty: Ty },
    Load { dest: String, ty: Ty, src: Operand, atomic: bool },
    Store { ty: Ty, val: Operand, dst: Operand, atomic: bool },
    Gep { dest: String, ty: Ty, base: Operand, indices: Vec<(Ty, Operand)> },
    BinOp { dest: String, op: String, ty: Ty, a: Operand, b: Operand },
    ICmp { dest: String, pred: String, ty: Ty, a: Operand, b: Operand },
    FCmp { dest: String, pred: String, ty: Ty, a: Operand, b: Operand },
    Cast { dest: String, op: String, from: Ty, val: Operand, to: Ty },
    Phi { dest: String, ty: Ty, incoming: Vec<(Operand, String)> },
    Call { dest: Option<String>, ret: Ty, callee: Callee, args: Vec<(Ty, Operand)>, variadic: bool },
    Ret { ty: Ty, val: Option<Operand> },
    Br { cond: Option<Operand>, t: String, f: Option<String> },
    Switch { ty: Ty, val: Operand, def: String, cases: Vec<(i128, String)> },
    Select { dest: String, cond: Operand, ty: Ty, a: Operand, b: Operand },
    Extract { dest: String, ty: Ty, val: Operand, idx: u32 },
    Insert { dest: String, ty: Ty, val: Operand, ins: Operand, ins_ty: Ty, idx: u32 },
    AtomicRmw { dest: Option<String>, op: String, ptr: Operand, val_ty: Ty, val: Operand },
    Cmpxchg { dest: String, ptr: Operand, ty: Ty, cmp: Operand, new: Operand, pair_ty: Ty },
    Unreachable,
}
#[derive(Clone, Debug)]
pub enum Callee { Sym(String), Reg(String) }
#[derive(Clone, Debug)]
pub enum Operand {
    Var(String), Int(i128), UInt(u128), Float(f64), Bool(bool),
    Null, Undef, Poison, ZeroInit, Global(String),
    ConstExpr(Box<ConstExpr>),
    StructLit(Vec<(Ty, Operand)>),
}
#[derive(Clone, Debug)]
pub enum ConstExpr { PtrToInt(Box<ConstExpr>), Gep(Ty, String, Vec<i128>) }

// ---------- type layout ----------
pub struct Layouts { pub named: FxHashMap<String, Ty> }
impl Layouts {
    pub fn size_align<'s>(&'s self, t: &'s Ty, seen: &mut Vec<&'s str>) -> (u64, u64) {
        match t {
            Ty::Void => (0,1), Ty::I1|Ty::I8 => (1,1), Ty::I16 => (2,2), Ty::I32|Ty::Float => (4,4),
            Ty::I64|Ty::Double|Ty::Ptr => (8,8), Ty::I128 => (16,16),
            Ty::Named(n) => {
                // `seen` is the recursion's guard against a self-referential
                // alias, and it is walked once per named layer of every size
                // query: borrowing the name keeps that guard free of the
                // allocation a `String` per layer would cost.
                let n = n.as_str();
                if seen.contains(&n) { return (8,8); }
                seen.push(n);
                // Borrow the registered type instead of deep-cloning it on
                // every size query: both borrows are shared, so the
                // recursion can walk the map entry in place.
                let r = match self.named.get(n) {
                    Some(inner) => self.size_align(inner, seen),
                    None => (0, 1),
                };
                seen.pop(); r
            }
            Ty::Struct(fields) => {
                if fields.is_empty() { return (0,1); }
                let mut off = 0u64; let mut maxal = 1u64;
                for f in fields {
                    // unit member {} : LLVM cannot have void; module_text writes {} for Unit? audit: layout.members map Unit->"{}" (lib 736), and member_llvm maps void->i8. The {} type size 0 in LLVM? Actually {} is empty struct size 0. member_llvm only used elsewhere. Treat EmptyStruct size 0 align1.
                    let (sz, al) = self.size_align(f, seen);
                    maxal = maxal.max(al);
                    off = align_up(off, al) + sz;
                }
                (align_up(off, maxal), maxal)
            }
            Ty::EmptyStruct => (0,1),
            Ty::Array(n, e) => { let (sz, al) = self.size_align(e, seen); (sz * *n, al) }
        }
    }
    pub fn field_offset(&self, struct_ty: &Ty, idx: u32) -> (u64, Ty) {
        let mut seen = Vec::new();
        let fields: &[Ty] = match struct_ty { Ty::Struct(f) => f, Ty::Named(n) => { match self.named.get(n) { Some(Ty::Struct(f)) => f, _ => &[] } }, _ => &[] };
        let mut off = 0u64;
        for (i, f) in fields.iter().enumerate() {
            let (sz, al) = self.size_align(f, &mut seen);
            off = align_up(off, al);
            if i as u32 == idx { return (off, f.clone()); }
            off += sz;
        }
        (off, Ty::I8)
    }
    pub fn elem_size(&self, t: &Ty) -> u64 { let mut s=Vec::new(); self.size_align(t,&mut s).0 }
}
pub fn align_up(x: u64, a: u64) -> u64 { if a<=1 {x} else { (x + a - 1) / a * a } }

/// The same address, `add` bytes further in — the second read of a value
/// narrower than a word, and nothing else: every shape below keeps its own
/// base register and displacement kind.
fn mem_plus(m: &Mem, add: i32) -> Mem {
    if add == 0 { return m.clone(); }
    match m {
        Mem::Base(b) => Mem::BaseDisp(*b, add),
        Mem::BaseDisp(b, d) => Mem::BaseDisp(*b, d + add),
        Mem::BaseIdxDisp(b, i, d) => Mem::BaseIdxDisp(*b, *i, d + add),
        Mem::Rip => Mem::RipDisp(add),
        Mem::RipDisp(d) => Mem::RipDisp(d + add),
        Mem::Sym(name, kind, a) => Mem::Sym(name.clone(), *kind, a + add),
    }
}

// ---------- parser ----------
/// A module assembled one item at a time.
///
/// Two feeds produce the same module: lines of IR text, which is what
/// `parse_module` has always read, and whole `Instr` values, which is what a
/// direct emitter can hand over without writing text first. They may interleave
/// — the module is built in the order items arrive — so a converted site and an
/// unconverted line keep their relative order inside a block.
pub struct ModuleBuilder {
    module: Module,
    /// Every symbol this module has taken, and which table took it.
    taken: FxHashMap<String, Taken>,
    cur: Option<Define>,
    label: String,
    instrs: Vec<Instr>,
    dirty: bool,
}
/// Which table a name reached first: a `declare` or a `define`.
#[derive(Clone, Copy)]
enum Taken { Declared, Defined }
impl Taken {
    fn verb(self) -> &'static str { match self { Taken::Declared => "declares", Taken::Defined => "defines" } }
}
impl Default for ModuleBuilder { fn default() -> Self { Self::new() } }
impl ModuleBuilder {
    pub fn new() -> Self {
        Self {
            module: Module { named: FxHashMap::default(), globals: Vec::new(), declares: Vec::new(), defines: Vec::new() },
            taken: FxHashMap::default(),
            cur: None,
            label: "entry".to_string(),
            instrs: Vec::new(),
            dirty: false,
        }
    }
    /// One line of module text, classified exactly as the whole-text reader did.
    pub fn line(&mut self, raw: &str) -> Result<(), String> {
        let line = raw.trim_ascii();
        if self.cur.is_some() {
            if line == "}" { self.close_define()?; return Ok(()); }
            if line.is_empty() || line.starts_with(';') { return Ok(()); }
            if line.ends_with(':') && !line.contains(' ') {
                self.end_block();
                self.label = line[..line.len() - 1].to_string();
                self.dirty = true;
                return Ok(());
            }
            self.dirty = true;
            let ins = parse_instr(line).map_err(|e| format!("{e} | in: {line}"))?;
            self.instrs.push(ins);
            return Ok(());
        }
        if line.is_empty() || line.starts_with(';') || line.starts_with("source_filename") || line.starts_with("target ") { return Ok(()); }
        if line.starts_with('%') {
            if let Some(eq) = find_eq_type(line) {
                let name = line[..eq].trim_ascii().trim_start_matches('%').to_string();
                let rhs = line[eq + 8..].trim_ascii();
                self.module.named.insert(name, parse_type_full(rhs)?);
            }
            return Ok(());
        }
        if line.starts_with('@') && find_eq(line).is_some() {
            if let Some(g) = parse_global(line)? { self.module.globals.push(g); }
            return Ok(());
        }
        if line.starts_with("declare ") {
            let declare = parse_declare(line)?;
            self.take(&declare.name, Taken::Declared)?;
            self.module.declares.push(declare);
            return Ok(());
        }
        if line.starts_with("define ") {
            self.cur = Some(parse_define_header(line)?);
            self.label = "entry".to_string();
            self.instrs.clear();
            self.dirty = false;
            return Ok(());
        }
        // attributes groups etc: ignore
        Ok(())
    }
    /// One instruction the emitter built directly, in emission order.
    pub fn instr(&mut self, i: Instr) -> Result<(), String> {
        if self.cur.is_none() { return Err("an instruction arrived outside a define".into()); }
        self.dirty = true;
        self.instrs.push(i);
        Ok(())
    }
    fn end_block(&mut self) {
        let has_blocks = self.cur.as_ref().map(|d| !d.blocks.is_empty()).unwrap_or(false);
        if self.dirty || !self.instrs.is_empty() || has_blocks {
            let instrs = std::mem::take(&mut self.instrs);
            let label = self.label.clone();
            if let Some(d) = self.cur.as_mut() { d.blocks.push(Block { label, instrs }); }
        }
    }
    fn close_define(&mut self) -> Result<(), String> {
        let instrs = std::mem::take(&mut self.instrs);
        let label = std::mem::take(&mut self.label);
        if let Some(mut d) = self.cur.take() {
            d.blocks.push(Block { label, instrs });
            self.take(&d.name, Taken::Defined)?;
            self.module.defines.push(d);
        }
        self.dirty = false;
        Ok(())
    }
    /// One name, one entry: the redefinition `clang` refuses.
    ///
    /// `clang` answers a module that carries a symbol twice — two `define`s of it,
    /// a `define` of a name already declared, or a `declare` of one already defined
    /// — with `error: invalid redefinition of function 'x'`. This reader recorded
    /// both and carried on, which is worse than dropping one: `defines_sig` took the
    /// last signature while every body was lowered in order, so the object held the
    /// symbol twice and a call bound to whichever body the linker's resolution order
    /// picked — a green build, a green run, and a body the IR never named. Taking the
    /// name is the moment the entry lands and the header is in hand, so the check is
    /// here rather than a second pass over the module at `finish`.
    fn take(&mut self, name: &str, as_: Taken) -> Result<(), String> {
        match self.taken.insert(name.to_owned(), as_) {
            None => Ok(()),
            Some(first) => Err(format!(
                "invalid redefinition of function '@{name}': the module already {} it",
                first.verb()
            )),
        }
    }
    /// The module as built. An unterminated define is closed rather than refused,
    /// which is what the line reader did when the text ran out inside one.
    pub fn finish(mut self) -> Result<Module, String> {
        if self.cur.is_some() { self.close_define()?; }
        Ok(self.module)
    }
}

/// `" = "` in one pass over the bytes.
///
/// Every needle here is ASCII text this compiler emitted, so the standard
/// library's two-way searcher — built per call for a multi-character needle, and
/// 2.7% of the whole run in the profile — is buying nothing a byte scan does not.
fn find_eq(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i + 2 < b.len() {
        if b[i] == b' ' && b[i + 1] == b'=' && b[i + 2] == b' ' { return Some(i); }
        i += 1;
    }
    None
}
/// `" = type "`, the named-type line's needle.
fn find_eq_type(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut i = 0;
    while i + 8 < b.len() {
        if b[i] == b' ' && b[i + 1] == b'=' && b[i + 2] == b' ' && b[i + 3] == b't'
            && b[i + 4] == b'y' && b[i + 5] == b'p' && b[i + 6] == b'e' && b[i + 7] == b' '
        { return Some(i); }
        i += 1;
    }
    None
}
pub fn parse_module(text: &str) -> Result<Module, String> {
    let mut b = ModuleBuilder::new();
    for raw in text.lines() {
        b.line(raw)?;
    }
    b.finish()
}
fn parse_global(line: &str) -> Result<Option<Global>, String> {
    // @name = [linkage] [unnamed_addr] (global|constant) <ty> <init>
    let eq = find_eq(line).ok_or("global without =")?;
    let name = line[1..eq].trim_ascii().to_string();
    let rest = line[eq+3..].trim_ascii();
    let mut linkage = String::new();
    let mut r = rest;
    for kw in ["private ", "linkonce_odr ", "internal ", "external "] {
        if r.starts_with(kw) { linkage = kw.trim_ascii().to_string(); r = r[kw.len()..].trim_ascii_start(); break; }
    }
    if r.starts_with("unnamed_addr ") { r = r["unnamed_addr ".len()..].trim_ascii_start(); }
    let (kind, after) = if r.starts_with("global ") { ("global", &r[7..]) } else if r.starts_with("constant ") { ("constant", &r[9..]) } else { return Ok(None) };
    let after = after.trim_ascii();
    if after.starts_with("ptr") && (after.trim_ascii() == "ptr" || kind == "global" && linkage=="external") {
        // external global ptr: rest is just "ptr"
        if after.trim_ascii() == "ptr" { return Ok(Some(Global{ name, linkage, kind: kind.to_string(), ty: Ty::Ptr, init: Init::External })); }
    }
    // ty then init: init is last token(s). Find by scanning: type parser consumes prefix.
    let (ty, rest2) = parse_type_prefix(after)?;
    let init_str = rest2.trim_ascii();
    // An `external` global with no initialiser is a symbol this module names and
    // does not own, whatever its type — not a zero of that type. Reading it as a
    // zero definition was the `ptr`-only special case above leaking into every
    // other type: two modules naming `@busty_argc = external global i32` then both
    // defined it and the link refused the program.
    if init_str.is_empty() && linkage == "external" {
        return Ok(Some(Global{ name, linkage, kind: kind.to_string(), ty, init: Init::External }));
    }
    let init = parse_init(&ty, init_str)?;
    Ok(Some(Global{ name, linkage, kind: kind.to_string(), ty, init }))
}
fn parse_init(ty: &Ty, s: &str) -> Result<Init, String> {
    if s == "null" { return Ok(Init::Null); }
    if s == "zeroinitializer" { return Ok(Init::Zero); }
    if s == "undef" { return Ok(Init::Zero); }
    // A struct or enum constant: every member is `Type Value`, and the member's
    // type says where it sits.
    if s.starts_with('{') && s.ends_with('}') {
        let mut members = Vec::new();
        for part in split_top(&s[1..s.len() - 1], ',') {
            let part = part.trim_ascii();
            if part.is_empty() { continue; }
            let (member_ty, rest) = parse_type_prefix(part)?;
            let init = parse_init(&member_ty, rest.trim_ascii())?;
            members.push((member_ty, init));
        }
        return Ok(Init::Agg(members));
    }
    // `ptr @name` at a member's own position, and `@name` once a member's type
    // token has been consumed (`{ ptr, i64 } { ptr @x, i64 6 }`).
    let address = s.strip_prefix("ptr @").or_else(|| s.strip_prefix('@'));
    if let Some(name) = address {
        return Ok(Init::Ptr(name.trim_ascii().to_string()));
    }
    // string constant c"..."
    if s.starts_with("c\"") {
        let bytes = decode_c_string(s)?;
        return Ok(Init::Str(bytes));
    }
    // A float constant, in either spelling the writer produces: a `double` is
    // written as `{:.17e}` and a `float` as the 64-bit hex form of the value it
    // was widened to (see `float_literal`, which writes both). What the object
    // wants is the bit pattern at the constant's own width, which is what the
    // writer's `Init::Int` holds and what this rebuilds — `serde_json`'s
    // `static POW10: [f64; 309]` is the table that reaches it.
    if matches!(ty, Ty::Float | Ty::Double) {
        let bits = match s.strip_prefix("0x") {
            Some(hex) => u64::from_str_radix(hex.trim_ascii(), 16)
                .ok()
                .map(|bits| match ty { Ty::Float => u64::from((f64::from_bits(bits) as f32).to_bits()), _ => bits }),
            None => s
                .trim_ascii()
                .parse::<f64>()
                .ok()
                .map(|value| match ty { Ty::Float => u64::from((value as f32).to_bits()), _ => value.to_bits() }),
        };
        let Some(bits) = bits else {
            return Err(format!("a float constant `{s}` whose value this reader cannot read"));
        };
        return Ok(Init::Int(u128::from(bits), ty.clone()));
    }
    // int literal
    if let Ok(v) = s.parse::<i128>() { return Ok(Init::Int(v as u128, ty.clone())); }
    // A raw pointer whose value is a number: `inttoptr (i64 5 to ptr)` is how the
    // text writer spells one, and the object wants the bit pattern itself — no
    // relocation, because the address is a constant and not a symbol.
    if let Some(inner) = s.strip_prefix("inttoptr") {
        if let Some(number) = inner.trim_ascii().strip_prefix("(i64 ").and_then(|rest| rest.split(" to ").next()) {
            if let Ok(v) = number.trim_ascii().parse::<i128>() {
                return Ok(Init::Int(v as u128, ty.clone()));
            }
        }
    }
    if s == "true" { return Ok(Init::Int(1, ty.clone())); }
    if s == "false" { return Ok(Init::Int(0, ty.clone())); }
    // array of ptrs: [i8 0, i8 1, ...] is typed; [ptr @a, ptr @b, ...] is the
    // untyped table a vtable is.
    if s.starts_with('[') && s.ends_with(']') {
        let inner = &s[1..s.len() - 1];
        if let Ty::Array(_, elem) = ty {
            if **elem == Ty::I8 {
                if let Some(bytes) = parse_byte_array(inner) {
                    return Ok(Init::Bytes(bytes));
                }
            }
        }
        let parts = split_top(inner, ',');
        if parts.iter().all(|part| {
            let p = part.trim_ascii();
            p.starts_with("ptr @") || p == "null"
        }) {
            let mut lst = Vec::new();
            for part in parts {
                let p = part.trim_ascii();
                if let Some(at) = p.rfind('@') { lst.push(p[at+1..].trim_ascii().to_string()); }
                else { lst.push("null".to_string()); }
            }
            return Ok(Init::PtrList(lst));
        }
        let Ty::Array(_, elem) = ty else {
            return Err(format!("an array initialiser for the non-array type `{ty:?}`"));
        };
        let mut elements = Vec::new();
        for part in parts {
            let part = part.trim_ascii();
            if part.is_empty() { continue; }
            let (element_ty, rest) = parse_type_prefix(part)?;
            let init = parse_init(&element_ty, rest.trim_ascii())?;
            let _ = &elem;
            elements.push((element_ty, init));
        }
        let elem = elements.first().map(|(ty, _)| ty.clone()).unwrap_or_else(|| *elem.clone());
        return Ok(Init::Arr(elem, elements.into_iter().map(|(_, init)| init).collect()));
    }
    // What no arm above reads is refused, never zeroed. A zero here is a wrong
    // constant that compiles and prints a plausible value — the only instrument
    // that sees it is the other encoder's answer agreeing with rustc while this
    // one does not — where a refusal names the initialiser and the form the
    // reader is missing. Every form the text writer places today has an arm
    // above, so this fires on a *new* spelling, which is exactly when someone
    // should be told rather than handed a silent `0`.
    Err(format!(
        "a `static` initialiser this reader cannot read (`{s}`): the text writer and the reader disagree, and a zero here would be a wrong constant rather than a missing one"
    ))
}
/// `i8 3, i8 5, …` read as the bytes themselves. `None` when a member is not a
/// plain `i8` literal, which sends the array back to the general reader.
fn parse_byte_array(inner: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    if inner.trim_ascii().is_empty() {
        return Some(out);
    }
    for part in split_top(inner, ',') {
        let rest = part.trim_ascii().strip_prefix("i8 ").or_else(|| part.trim_ascii().strip_prefix("i8\t"))?;
        let value: i64 = rest.trim_ascii().parse().ok()?;
        out.push((value as i8) as u8);
    }
    Some(out)
}

pub fn decode_c_string(s: &str) -> Result<Vec<u8>, String> {
    // s like c"...\00..."  (LLVM escapes: \XX hex)
    let start = s.find('"').ok_or("no quote")?;
    // find closing quote not preceded by unescaped? emitter escapes " as \22 so next " is end
    let end = s[start+1..].find('"').map(|i| start+1+i).ok_or("unterminated")?;
    let inner = &s[start+1..end];
    let mut out = Vec::new(); let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            // A backslash is written either as itself or as two hex digits, and
            // both spellings mean the same byte.
            match chars.peek().copied() {
                Some('\\') | Some('"') => { let lit = chars.next().unwrap(); out.push(lit as u8); }
                _ => {
                    let h1 = chars.next().ok_or("bad escape")?;
                    let h2 = chars.next().ok_or("bad escape")?;
                    let mut hex = String::with_capacity(2);
                    hex.push(h1);
                    hex.push(h2);
                    out.push(u8::from_str_radix(&hex, 16).map_err(|_| "bad hex escape")?);
                }
            }
        } else { let mut buf=[0u8;4]; out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes()); }
    }
    Ok(out)
}
fn parse_declare(line: &str) -> Result<Declare, String> {
    // declare [ccc] <ret> @name(params) [attrs]
    let mut rest = line.strip_prefix("declare ").unwrap().trim_ascii();
    let mut c_abi = false;
    if let Some(after) = rest.strip_prefix("ccc") {
        if after.starts_with(char::is_whitespace) {
            c_abi = true;
            rest = after.trim_ascii_start();
        }
    }
    let at = rest.rfind('@').ok_or("declare no @")?;
    // ret is before @, trimmed, may contain { } [ ]
    let ret_s = rest[..at].trim_ascii();
    let ret = parse_type_full(ret_s)?;
    let after = &rest[at+1..];
    let lp = after.find('(').ok_or("declare no (")?;
    let name = after[..lp].trim_ascii().to_string();
    let rp = find_matching(after, lp)?;
    let params_s = &after[lp+1..rp];
    let (params, variadic) = parse_param_types(params_s);
    Ok(Declare{ ret, name, params, variadic, c_abi })
}
fn parse_param_types(s: &str) -> (Vec<Ty>, bool) {
    let s = s.trim_ascii();
    if s.is_empty() { return (vec![], false); }
    let mut variadic = false;
    let mut out = Vec::new();
    for p in split_top(s, ',') {
        let p = p.trim_ascii();
        if p == "..." { variadic = true; break; }
        // strip attrs noundef etc from end of single param piece: tokens after type
        let ty = parse_type_prefix(p).map(|(t,_)| t).unwrap_or(Ty::I64);
        out.push(ty);
    }
    (out, variadic)
}
/// The `define` header: linkage, result type, name and parameters.
/// Its body arrives line by line through `ModuleBuilder`.
fn parse_define_header(line: &str) -> Result<Define, String> {
    // define [linkage] <ret> @name(params) {
    let rest = line.strip_prefix("define ").unwrap().trim_ascii();
    let mut linkage = String::new(); let mut r = rest;
    for kw in ["linkonce_odr ", "internal ", "private ", "external "] { if r.starts_with(kw) { linkage = kw.trim_ascii().to_string(); r = r[kw.len()..].trim_ascii_start(); break; } }
    let at = r.find('@').ok_or("define no @")?;
    let ret = parse_type_full(r[..at].trim_ascii())?;
    let after = &r[at+1..];
    let lp = after.find('(').ok_or("define no (")?;
    let name = after[..lp].trim_ascii().to_string();
    let rp = find_matching(after, lp)?;
    let params_s = &after[lp+1..rp];
    let mut params: Vec<(Ty,String)> = Vec::new();
    if !params_s.trim_ascii().is_empty() {
        for p in split_top(params_s, ',') {
            let p = p.trim_ascii();
            // form: <ty> [noundef] [%name]
            let (ty, op) = parse_typed_value(p)?;
            let pname = match op { Operand::Var(v) => v, _ => String::new() };
            params.push((ty, pname));
        }
    }
    Ok(Define{ linkage, ret, name, params, blocks: Vec::new() })
}
fn parse_instr(s: &str) -> Result<Instr, String> {
    // assigned?
    let (dest, body) = if s.starts_with('%') {
        if let Some(eq) = find_eq(s) { (Some(s[1..eq].trim_ascii().to_string()), s[eq+3..].trim_ascii()) } else { (None, s) }
    } else { (None, s) };
    let body0 = body;
    // strip trailing metadata !... (none expected, but be safe: tokens after last operand?) ignore
    if body0.starts_with("alloca ") {
        let (_, _, _) = ((),(),());
        let rest = body0[7..].trim_ascii();
        let (ty, _) = parse_type_prefix(rest)?;
        return Ok(Instr::Alloca{ dest: dest.ok_or("alloca no dest")?, ty });
    }
    if body0.starts_with("load ") || body0.starts_with("load atomic ") {
        let atomic = body0.starts_with("load atomic ");
        let rest = body0.strip_prefix("load atomic ").or_else(|| body0.strip_prefix("load ")).unwrap().trim_ascii();
        let (ty, rest2) = parse_type_prefix(rest)?;
        // rest2: , ptr <op> [, align N] [, syncscope...] [seq_cst ordering tokens after align? atomic: , ptr %x seq_cst, align 8]
        let src = parse_ptr_operand(rest2)?;
        return Ok(Instr::Load{ dest: dest.ok_or("load dest")?, ty, src, atomic });
    }
    if body0.starts_with("store ") || body0.starts_with("store atomic ") {
        let atomic = body0.starts_with("store atomic ");
        let rest = body0.strip_prefix("store atomic ").or_else(|| body0.strip_prefix("store ")).unwrap().trim_ascii();
        let (ty2, valop, dst) = parse_store_operands(rest)?;
        return Ok(Instr::Store{ ty: ty2, val: valop, dst, atomic });
    }
    if body0.starts_with("getelementptr ") {
        let rest = body0.strip_prefix("getelementptr ").unwrap().trim_ascii();
        let rest = rest.strip_prefix("inbounds ").unwrap_or(rest).trim_ascii();
        let (ty, rest2) = parse_type_prefix(rest)?;
        // rest2: , ptr <base> (, <ty> <idx>)*
        let parts = split_top_comma(rest2);
        // parts[0] is "ptr <base>" or "<ty?>..." actually parse_type_prefix consumed ty, rest2 starts with ", ptr ..."
        let base = parse_ptr_operand(&rest2)?;
        let mut indices = Vec::new();
        // recompute parts after base: split remaining by top commas
        // Simpler: tokenise rest2 segments
        let segs = split_top_comma(&rest2);
        let skip_n = if segs.first().map(|s| s.trim_ascii().is_empty()).unwrap_or(false) { 2 } else { 1 };
        for seg in segs.iter().skip(skip_n) {
            let seg = seg.trim_ascii();
            if seg.is_empty() { continue; }
            let (ity, op) = parse_typed_value(seg)?;
            indices.push((ity, op));
        }
        let _ = parts;
        return Ok(Instr::Gep{ dest: dest.ok_or("gep dest")?, ty, base, indices });
    }
    if body0.starts_with("call ") || body0.starts_with("tail call ") || body0.starts_with("musttail call ") {
        return parse_call(dest, body0);
    }
    if body0.starts_with("ret ") {
        let rest = body0[4..].trim_ascii();
        if rest == "void" { return Ok(Instr::Ret{ ty: Ty::Void, val: None }); }
        let (ty, op) = parse_typed_value(rest)?;
        return Ok(Instr::Ret{ ty, val: Some(op) });
    }
    if body0.starts_with("br ") {
        let rest = body0[3..].trim_ascii();
        if let Some(r2) = rest.strip_prefix("label ") {
            return Ok(Instr::Br{ cond: None, t: label_name(r2), f: None });
        }
        // br i1 %c, label %t, label %f
        let segs = split_top_comma(rest);
        let (cty, cop) = parse_typed_value(segs[0].trim_ascii())?;
        let _ = cty;
        let t = segs[1].trim_ascii().strip_prefix("label ").map(label_name).unwrap_or_default();
        let f = segs.get(2).and_then(|x| x.trim_ascii().strip_prefix("label ")).map(label_name);
        return Ok(Instr::Br{ cond: Some(cop), t, f });
    }
    if body0.starts_with("switch ") {
        let rest = body0[7..].trim_ascii();
        // switch i32 %v, label %def [ i32 K, label %l ... ]
        let lb = rest.find('[').ok_or("switch [")?;
        let head = rest[..lb].trim_ascii().trim_end_matches(',');
        let segs = split_top_comma(head);
        let (ty, op) = parse_typed_value(segs[0].trim_ascii())?;
        let def = segs[1].trim_ascii().strip_prefix("label ").map(label_name).ok_or("switch def")?;
        let rb = rest.rfind(']').unwrap_or(rest.len());
        let cases_s = &rest[lb+1..rb];
        // A case is `<ty> <key>, label %<label>`, and LLVM puts the comma
        // between a case's key and its label rather than between cases:
        // `[ i32 0, label %a i32 1, label %b ]`. Reading the key and then
        // looking for `label` without allowing that comma found no case at all,
        // which lowered a disjoint enum's tag switch as "always default" — the
        // drop-glue arms were emitted and never branched to, so an enum's
        // payload was never dropped.
        let mut cases = Vec::new();
        let mut at = cases_s.trim_ascii_start();
        while !at.is_empty() {
            let after_type = at.find(char::is_whitespace).ok_or_else(|| format!("switch case {at:?} has no key"))?;
            at = at[after_type..].trim_ascii_start();
            let key_end = at.find(|c: char| c == ',' || c.is_whitespace()).unwrap_or(at.len());
            let key: i128 = at[..key_end].parse().map_err(|_| format!("switch key {:?}", &at[..key_end]))?;
            let after_key = at[key_end..].trim_ascii_start().strip_prefix(',').ok_or_else(|| format!("switch case {at:?} has no label"))?;
            let after_label = after_key.trim_ascii_start().strip_prefix("label").ok_or_else(|| format!("switch case {at:?} has no label"))?.trim_ascii_start();
            let name_end = after_label.find(|c: char| c == ',' || c.is_whitespace()).unwrap_or(after_label.len());
            cases.push((key, label_name(&after_label[..name_end])));
            at = after_label[name_end..].trim_ascii_start();
        }
        return Ok(Instr::Switch{ ty, val: op, def, cases });
    }
    if body0.starts_with("unreachable") { return Ok(Instr::Unreachable); }
    if body0.starts_with("phi ") {
        let rest = body0[4..].trim_ascii();
        let (ty, rest2) = parse_type_prefix(rest)?;
        // rest2: [ %v, %bb ], [ ... ]
        let mut incoming = Vec::new();
        let mut idx = 0usize; let s2 = rest2;
        while idx < s2.len() {
            if s2.as_bytes()[idx]==b'[' {
                let e = s2[idx..].find(']').map(|x| idx+x).unwrap_or(s2.len());
                let inside = &s2[idx+1..e];
                let parts = split_top(inside, ',');
                if parts.len()>=2 {
                    let v = parse_value_token(parts[0].trim_ascii(), &ty);
                    incoming.push((v, label_name(parts[1].trim_ascii())));
                }
                idx = e+1;
            } else { idx+=1; }
        }
        return Ok(Instr::Phi{ dest: dest.ok_or("phi dest")?, ty, incoming });
    }
    if body0.starts_with("select ") {
        let rest = body0[7..].trim_ascii();
        let segs = split_top_comma(rest);
        let (_, cond) = parse_typed_value(segs[0].trim_ascii())?;
        let (ty, a) = parse_typed_value(segs[1].trim_ascii())?;
        let (_, b) = parse_typed_value(segs[2].trim_ascii())?;
        return Ok(Instr::Select{ dest: dest.ok_or("select dest")?, cond, ty, a, b });
    }
    if body0.starts_with("extractvalue ") {
        let rest = body0[13..].trim_ascii();
        let (ty, op, rest2) = parse_typed_value_full(rest)?;
        let idx: u32 = rest2.trim_ascii().trim_start_matches(',').trim_ascii().parse().unwrap_or(0);
        return Ok(Instr::Extract{ dest: dest.ok_or("extract dest")?, ty, val: op, idx });
    }
    if body0.starts_with("insertvalue ") {
        let rest = body0[12..].trim_ascii();
        // <ty> <val>, <ins_ty> <ins>, <idx>
        let segs = split_top_comma(rest);
        let (ty, val) = parse_typed_value(segs[0].trim_ascii())?;
        let (ity, iop) = parse_typed_value(segs[1].trim_ascii())?;
        let idx: u32 = segs[2].trim_ascii().parse().unwrap_or(0);
        return Ok(Instr::Insert{ dest: dest.ok_or("insert dest")?, ty, val, ins: iop, ins_ty: ity, idx });
    }
    if body0.starts_with("atomicrmw ") {
        let rest = body0[10..].trim_ascii();
        let mut toks = rest.splitn(2, ' ');
        let op = toks.next().unwrap_or("").to_string();
        let r2 = toks.next().unwrap_or("");
        // format: atomicrmw add ptr %p, i64 %v seq_cst -- split on the top-level
        // comma; a typed-value parse of "ptr %p, ..." fails on the comma.
        let segs = split_top_comma(r2);
        let ptr_op = parse_value_str(segs[0].trim_ascii().trim_start_matches("ptr ").trim_ascii(), &Ty::Ptr)?;
        let (vty, vop) = parse_typed_value(strip_ordering(segs[1].trim_ascii()))?;
        return Ok(Instr::AtomicRmw{ dest, op, ptr: ptr_op, val_ty: vty, val: vop });
    }
    if body0.starts_with("cmpxchg ") {
        let rest = body0[8..].trim_ascii();
        let segs = split_top_comma(rest);
        let ptr_op = parse_value_str(segs[0].trim_ascii().trim_start_matches("ptr ").trim_ascii(), &Ty::Ptr)?;
        let (ty, cmp_op) = parse_typed_value(segs[1].trim_ascii())?;
        let (_, new_op) = parse_typed_value(strip_ordering(segs[2].trim_ascii()))?;
        let pair_ty = Ty::Struct(vec![ty.clone(), Ty::I1]);
        return Ok(Instr::Cmpxchg{ dest: dest.ok_or("cmpxchg dest")?, ptr: ptr_op, ty, cmp: cmp_op, new: new_op, pair_ty });
    }
    // binops / casts / icmp / fcmp : dest required, first word is op
    let opword = body0.split_whitespace().next().unwrap_or("");
    let binops = ["add","sub","mul","udiv","sdiv","urem","srem","shl","lshr","ashr","and","or","xor","fadd","fsub","fmul","fdiv","frem"];
    if binops.contains(&opword) {
        let rest = body0[opword.len()..].trim_ascii();
        let segs = split_top_comma(rest);
        let (ty, a) = parse_typed_value(segs[0].trim_ascii())?;
        let b = parse_value_str(segs[1].trim_ascii(), &ty)?;
        return Ok(Instr::BinOp{ dest: dest.ok_or("binop dest")?, op: opword.to_string(), ty, a, b });
    }
    if opword=="icmp" || opword=="fcmp" {
        let rest = body0[opword.len()..].trim_ascii();
        let mut sp = rest.splitn(2, ' ');
        let pred = sp.next().unwrap_or("eq").to_string();
        let r2 = sp.next().unwrap_or("").trim_ascii();
        let segs = split_top_comma(r2);
        let (ty, a) = parse_typed_value(segs[0].trim_ascii())?;
        let b = parse_value_str(segs[1].trim_ascii(), &ty)?;
        if opword=="icmp" { return Ok(Instr::ICmp{ dest: dest.ok_or("icmp dest")?, pred, ty, a, b }); }
        return Ok(Instr::FCmp{ dest: dest.ok_or("fcmp dest")?, pred, ty, a, b });
    }
    let casts = ["trunc","zext","sext","fptrunc","fpext","fptoui","fptosi","uitofp","sitofp","ptrtoint","inttoptr","bitcast"];
    if casts.contains(&opword) {
        let rest = body0[opword.len()..].trim_ascii();
        // <fromty> <val> to <toty>
        let topos = find_to(rest).ok_or("cast no to")?;
        let left = rest[..topos].trim_ascii(); let right = rest[topos+4..].trim_ascii();
        let (from, val) = parse_typed_value(left)?;
        let to = parse_type_full(right)?;
        return Ok(Instr::Cast{ dest: dest.ok_or("cast dest")?, op: opword.to_string(), from, val, to });
    }
    if opword=="fneg" {
        let rest = body0[5..].trim_ascii();
        let (ty, a) = parse_typed_value(rest)?;
        return Ok(Instr::BinOp{ dest: dest.ok_or("fneg dest")?, op: "fneg".to_string(), ty, a, b: Operand::Float(0.0) });
    }
    Err(format!("unsupported instruction: {s}"))
}
fn strip_ordering(s: &str) -> &str {
    // remove trailing ordering words seq_cst/acquire/release/acq_rel/monotonic/unordered
    let mut r = s.trim_ascii();
    for w in [" seq_cst", " acquire", " release", " acq_rel", " monotonic", " unordered"] { if r.ends_with(w) { r = r[..r.len()-w.len()].trim_ascii(); } }
    r
}
fn find_to(s: &str) -> Option<usize> {
    // find " to " at top level (depth 0)
    let b = s.as_bytes(); let mut depth = 0i32; let mut i=0;
    while i+3 < b.len() {
        match b[i] as char { '{'|'['|'(' => depth+=1, '}'|']'|')' => depth-=1, _ => {} }
        if depth==0 && &s[i..i+4]==" to " { return Some(i); }
        i+=1;
    }
    None
}
fn label_name(s: &str) -> String { s.trim_ascii().trim_start_matches("label ").trim_ascii().trim_start_matches('%').trim_ascii().to_string() }
fn parse_ptr_operand(rest2: &str) -> Result<Operand, String> {
    // rest2 begins with ", ptr <op>" or "ptr <op>" segments; take after first "ptr "
    let s = rest2.trim_ascii();
    let s = s.strip_prefix(',').map(|x| x.trim_ascii()).unwrap_or(s);
    if let Some(r) = s.strip_prefix("ptr ") {
        // value token until top-level comma
        let segs = split_top_comma(r);
        let tok = segs[0].trim_ascii();
        // strip trailing ordering for atomic loads: "seq_cst" token after value in same segment? atomic form: ptr %x seq_cst, align ...
        let tok2 = tok.split_whitespace().next().unwrap_or(tok);
        return Ok(parse_value_token(tok2, &Ty::Ptr));
    }
    if let Some(r) = s.strip_prefix('@') { return Ok(Operand::Global(r.to_string())); }
    Ok(parse_value_token(s.split(',').next().unwrap_or("").trim_ascii(), &Ty::Ptr))
}
fn parse_store_operands(rest: &str) -> Result<(Ty, Operand, Operand), String> {
    // "<ty> <val>, ptr <dst>[, align..][ seq_cst]"
    // find ", ptr " at top level
    let idx = find_ptr_comma(rest).ok_or("store no , ptr")?;
    let left = rest[..idx].trim_ascii();
    let right = rest[idx+2..].trim_ascii(); // "ptr <dst>..."
    let (ty, val) = parse_typed_value(left)?;
    let dst_s = right.strip_prefix("ptr ").unwrap_or(right).trim_ascii();
    let dst_tok = dst_s.split(|c| c==',' || c==' ').next().unwrap_or("");
    // atomic store: "store atomic i64 %v, ptr %p seq_cst, align 8" dst token still first
    let dst = parse_value_token(dst_tok, &Ty::Ptr);
    Ok((ty, val, dst))
}
fn find_ptr_comma(s: &str) -> Option<usize> {
    let b = s.as_bytes(); let mut depth=0i32; let mut i=0;
    while i < b.len() {
        match b[i] as char { '{'|'['|'(' => depth+=1, '}'|']'|')' => depth-=1, _ => {} }
        if depth==0 && s[i..].starts_with(", ptr ") { return Some(i); }
        // also ",ptr @" constant forms? emitter uses ", ptr "
        i+=1;
    }
    None
}
fn parse_call(dest: Option<String>, body: &str) -> Result<Instr, String> {
    let mut rest = body;
    for p in ["tail call ", "musttail call ", "call "] { if let Some(r) = rest.strip_prefix(p) { rest = r.trim_ascii(); break; } }
    // rest: [fast-math flags?] <ret> [(typed)] @callee(args) | <ret> %callee(args)
    // find callee: '@' or '%' that precedes '('
    // ret may be "{ i32, i1 }" etc. Find first '(' that opens callee args: scan for @ or %var followed by '('
    let bytes = rest.as_bytes();
    let mut callee_pos: Option<usize> = None; let mut is_at = true;
    let mut i=0;
    while i < bytes.len() {
        if bytes[i]==b'@' || bytes[i]==b'%' {
            // check this token is followed (after name) by '('
            let mut j=i+1;
            while j<bytes.len() && (bytes[j] as char).is_ascii_alphanumeric() || bytes[j]==b'_' || bytes[j]==b'.' || bytes[j]==b'$' || bytes[j]==b'-' { j+=1; }
            let mut k=j; while k<bytes.len() && (bytes[k] as char).is_whitespace() { k+=1; }
            if k<bytes.len() && bytes[k]==b'(' { callee_pos=Some(i); is_at = bytes[i]==b'@'; break; }
            i=j;
        } else if bytes[i]==b'(' {
            // typed function pointer syntax: call ret (types) @name(...) -> skip this '('
            i+=1;
        } else { i+=1; }
    }
    let cpos = callee_pos.ok_or(format!("call no callee: {body}"))?;
    let ret_s = rest[..cpos].trim_ascii();
    // strip function type "(...)" prefix if present: ret_s may end with ")" of typed sig
    let ret_clean = {
        let mut r = ret_s;
        // remove trailing "(...)" group(s)
        loop {
            let t = r.trim_ascii_end();
            if t.ends_with(')') {
                if let Some(lp) = find_matching_rev(t) { r = t[..lp].trim_ascii(); continue; }
            }
            break;
        }
        r.trim_ascii()
    };
    let ret = if ret_clean.is_empty() { Ty::Void } else { parse_type_full(ret_clean)? };
    let mut j=cpos+1;
    while j<bytes.len() && ((bytes[j] as char).is_ascii_alphanumeric() || bytes[j]==b'_' || bytes[j]==b'.' || bytes[j]==b'$' || bytes[j]==b'-') { j+=1; }
    let cname = rest[cpos+1..j].to_string();
    let callee = if is_at { Callee::Sym(cname) } else { Callee::Reg(cname) };
    let mut k=j; while k<bytes.len() && (bytes[k] as char).is_whitespace() { k+=1; }
    if k>=bytes.len() || bytes[k]!=b'(' { return Err("call no args (".into()); }
    let rp = find_matching(rest, k)?;
    let args_s = &rest[k+1..rp];
    let mut args: Vec<(Ty, Operand)> = Vec::new();
    let mut variadic = false;
    if !args_s.trim_ascii().is_empty() {
        for part in split_top(args_s, ',') {
            let p = part.trim_ascii();
            if p=="..." { variadic=true; continue; }
            // typed operand: may be "i64 4", "ptr @g", "ptr null", "{ ptr, i64 } { ptr @g, i64 1 }", "i64 ptrtoint (...)"
            let (ty, op) = parse_typed_value(p)?;
            args.push((ty, op));
        }
    }
    Ok(Instr::Call{ dest, ret, callee, args, variadic })
}
fn find_matching_rev(s: &str) -> Option<usize> {
    // s ends with ')', find its '('
    let b=s.as_bytes(); let mut depth=0i32;
    let mut i=b.len();
    while i>0 { i-=1; match b[i] as char { ')' => depth+=1, '(' => { depth-=1; if depth==0 { return Some(i); } }, _=>{} } }
    None
}
pub fn find_matching(s: &str, open: usize) -> Result<usize, String> {
    let b=s.as_bytes(); let mut depth=0i32;
    for i in open..b.len() {
        match b[i] as char { '('|'{'|'[' => depth+=1, ')' => { depth-=1; if depth==0 {return Ok(i);} }, '}'|']' => depth-=1, '"' => { /* skip string */ }, _=>{} }
    }
    Err("unbalanced".into())
}
/// The top-level pieces of `s` between `sep`, as slices of `s`.
///
/// Slices, not fresh `String`s: every caller trims a piece and parses it, and
/// nothing keeps one, so the per-field allocation this used to make was a copy
/// of the input for no reader — on the hottest path in the compiler, where the
/// IR text is read back line by line (`tier:10k` spends ~22% of its
/// instructions in `malloc`/`free`).
pub fn split_top(s: &str, sep: char) -> Vec<&str> {
    let Some(sep) = (sep.is_ascii()).then_some(sep as u8) else { return split_top_unicode(s, sep) };
    // Every separator the IR uses is ASCII, so walk bytes and slice the input
    // instead of decoding chars into a fresh String one at a time.
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(4);
    let mut start = 0usize;
    let mut depth = 0i32;
    let mut inq = false;
    let mut esc = false;
    for (i, &c) in b.iter().enumerate() {
        if esc { esc = false; continue; }
        if inq {
            match c { b'\\' => esc = true, b'"' => inq = false, _ => {} }
            continue;
        }
        match c {
            b'"' => inq = true,
            b'{' | b'[' | b'(' => depth += 1,
            b'}' | b']' | b')' => depth -= 1,
            _ if c == sep && depth == 0 => { out.push(&s[start..i]); start = i + 1; }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}
fn split_top_unicode(s: &str, sep: char) -> Vec<&str> {
    let mut out=Vec::new(); let mut depth=0i32; let mut start=0usize; let mut inq=false; let mut esc=false;
    for (i, c) in s.char_indices() {
        if esc { esc=false; continue; }
        if c=='\\' && inq { esc=true; continue; }
        if c=='"' { inq=!inq; continue; }
        if !inq { match c { '{'|'['|'(' => depth+=1, '}'|']'|')' => depth-=1, _=>{} } }
        if c==sep && depth==0 && !inq { out.push(&s[start..i]); start = i + c.len_utf8(); }
    }
    out.push(&s[start..]); out
}
fn split_top_comma(s: &str) -> Vec<&str> { split_top(s, ',') }
// parse "<ty> <value> [rest]" where value may be: %var, @glob, number, true/false/null/undef/poison/zeroinitializer,
//   float literal, struct literal "{...}", constexpr "ptrtoint (...)" / "getelementptr (...)"
fn parse_typed_value(s: &str) -> Result<(Ty, Operand), String> {
    let (ty, rest) = parse_type_prefix(s.trim_ascii())?;
    let mut r = rest.trim_ascii();
    loop {
        let mut stripped = false;
        for a in ["noundef ", "zeroext ", "signext ", "inreg ", "returned ", "nocapture ", "readonly ", "writeonly ", "nonnull ", "nest "] {
            if let Some(x) = r.strip_prefix(a) { r = x.trim_ascii_start(); stripped = true; break; }
        }
        if !stripped { break; }
    }
    // dereferenceable(N) attr
    if r.starts_with("dereferenceable(") { if let Some(cp) = r.find(')') { r = r[cp+1..].trim_ascii_start(); } }
    let op = parse_value_str(r, &ty)?;
    Ok((ty, op))
}
fn parse_typed_value_full(s: &str) -> Result<(Ty, Operand, String), String> {
    let (ty, rest) = parse_type_prefix(s.trim_ascii())?;
    // value token: for struct lit / constexpr need full; for scalars first token-ish (but int may be -5) ; take up to top comma
    let segs = split_top_comma(rest);
    let vstr = segs[0].trim_ascii();
    // rest after value: rejoin remaining segs with ","
    let after = if segs.len()>1 { segs[1..].join(",") } else { String::new() };
    let op = parse_value_str(vstr, &ty)?;
    Ok((ty, op, after))
}
/// The name a `%var` or `@global` token carries, as a slice of the token.
///
/// One allocation per operand is the floor (the `Operand` owns its name), so
/// this exists to make it exactly one: collecting from a `char` iterator
/// grows the `String` from empty instead, which is several allocations and a
/// memcpy per character for a name the length of which is already known.
fn operand_name(s: &str) -> &str {
    let end = s[1..].find(|c: char| !(c.is_ascii_alphanumeric()||c=='_'||c=='.'||c=='$'||c=='-')).map(|i| i+1).unwrap_or(s.len());
    &s[1..end]
}
fn parse_value_str(s: &str, ty: &Ty) -> Result<Operand, String> {
    let s = s.trim_ascii();
    if s == "undef" { return Ok(Operand::Undef); }
    if s == "poison" { return Ok(Operand::Poison); }
    if s == "zeroinitializer" { return Ok(Operand::ZeroInit); }
    if s == "null" { return Ok(Operand::Null); }
    if s == "true" { return Ok(Operand::Bool(true)); }
    if s == "false" { return Ok(Operand::Bool(false)); }
    if s.starts_with('%') {
        return Ok(Operand::Var(operand_name(s).to_string()));
    }
    if s.starts_with('@') {
        return Ok(Operand::Global(operand_name(s).to_string()));
    }
    if s.starts_with('{') {
        // struct literal { ty val, ... } possibly nested; parse fields
        let e = s.rfind('}').ok_or("struct lit")?;
        let inner = &s[1..e];
        let mut fields = Vec::new();
        if !inner.trim_ascii().is_empty() {
            for part in split_top(inner, ',') {
                let (fty, fop) = parse_typed_value(part.trim_ascii())?;
                fields.push((fty, fop));
            }
        }
        return Ok(Operand::StructLit(fields));
    }
    if s.starts_with('[') {
        // array literal: treat as structlit-like (flatten) - lowered as aggregate bits via fields
        let e = s.rfind(']').unwrap_or(s.len());
        let inner = &s[1..e];
        let mut fields = Vec::new();
        if !inner.trim_ascii().is_empty() { for part in split_top(inner, ',') { let (fty,fop)=parse_typed_value(part.trim_ascii())?; fields.push((fty,fop)); } }
        return Ok(Operand::StructLit(fields));
    }
    if s.starts_with("ptrtoint") || s.starts_with("inttoptr") || s.starts_with("getelementptr") || s.starts_with("bitcast") {
        // constexpr: capture whole parenthesised
        if let Some(lp) = s.find('(') {
            if let Ok(rp) = find_matching(s, lp) {
                let inner = &s[lp+1..rp];
                if s.starts_with("ptrtoint") {
                    // inner: ptr getelementptr (ty, ptr null, i32 N) to iN  -> compute size
                    // parse gep type and index
                    let ce = parse_constexpr_gep(inner)?;
                    return Ok(Operand::ConstExpr(Box::new(ConstExpr::PtrToInt(Box::new(ce)))));
                }
                if s.starts_with("getelementptr") {
                    let ce = parse_constexpr_gep(inner)?;
                    return Ok(Operand::ConstExpr(Box::new(ce)));
                }
            }
        }
        return Err(format!("bad constexpr {s}"));
    }
    // number / float (may be hex float 0x... for inf/nan, or decimal exponent)
    let tok = s.split_whitespace().next().unwrap_or(s);
    if matches!(ty, Ty::Float|Ty::Double) {
        if let Some(hex) = tok.strip_prefix("0x") {
            if let Ok(bits) = u64::from_str_radix(hex, 16) {
                // LLVM's hex float is the bit pattern of the *double* the constant
                // was written as, whatever the destination type: narrowing it to
                // `f32` here is what makes `1.5f32` come out as `1.5f32` instead of
                // as the low half of its double.
                let v = if *ty==Ty::Float { (f64::from_bits(bits) as f32) as f64 } else { f64::from_bits(bits) };
                return Ok(Operand::Float(v));
            }
        }
        if let Ok(v) = tok.parse::<f64>() { return Ok(Operand::Float(v)); }
        if tok=="inf" { return Ok(Operand::Float(f64::INFINITY)); }
        if tok=="-inf" { return Ok(Operand::Float(f64::NEG_INFINITY)); }
        if tok=="nan" { return Ok(Operand::Float(f64::NAN)); }
        return Err(format!("bad float {tok}"));
    }
    if let Ok(v) = tok.parse::<i128>() { return Ok(Operand::Int(v)); }
    if let Ok(v) = tok.parse::<u128>() { return Ok(Operand::UInt(v)); }
    if tok.starts_with("0x") { if let Ok(v)=u128::from_str_radix(&tok[2..],16) { return Ok(Operand::UInt(v)); } }
    // fallback: treat as var-less int 0 (should not happen)
    Err(format!("unparsed value '{s}' for ty {ty:?}"))
}
fn parse_constexpr_gep(inner: &str) -> Result<ConstExpr, String> {
    // inner for getelementptr: "<ty>, ptr null, i32 N"  (for ptrtoint wraps full gep(...)...to..)
    let s = inner.trim_ascii();
    let s2 = if s.starts_with("ptr getelementptr") {
        let lp = s.find('(').ok_or("ce (")?;
        let rp = find_matching(s, lp)?;
        &s[lp+1..rp]
    } else { s };
    let segs = split_top_comma(s2);
    if segs.len() < 2 { return Err("ce gep segs".into()); }
    let ty = parse_type_full(segs[0].trim_ascii())?;
    let mut idxs = Vec::new();
    for seg in segs.iter().skip(2) {
        let (_, op) = parse_typed_value(seg.trim_ascii())?;
        match op { Operand::Int(v) => idxs.push(v), Operand::UInt(v) => idxs.push(v as i128), _ => idxs.push(0), }
    }
    Ok(ConstExpr::Gep(ty, "null".to_string(), idxs))
}
fn parse_value_token(tok: &str, ty: &Ty) -> Operand {
    parse_value_str(tok, ty).unwrap_or(Operand::Int(0))
}
// ---- type parsing ----
pub fn parse_type_full(s: &str) -> Result<Ty, String> { let (t, rest) = parse_type_prefix(s.trim_ascii())?; let _=rest; Ok(t) }
pub fn parse_type_prefix(s: &str) -> Result<(Ty, &str), String> {
    let s = s.trim_ascii_start();
    if s.starts_with('{') {
        // find matching }
        let e = find_matching_brace(s).ok_or("struct type")?;
        let inner = &s[1..e];
        if inner.trim_ascii().is_empty() { return Ok((Ty::EmptyStruct, &s[e+1..])); }
        let mut fields = Vec::new();
        for part in split_top(inner, ',') {
            let (fty, _) = parse_type_prefix(part.trim_ascii())?;
            fields.push(fty);
        }
        return Ok((Ty::Struct(fields), &s[e+1..]));
    }
    if s.starts_with('[') {
        // `[N x T]`, where `T` is any type including another array: the closing
        // bracket is the *matching* one, so `[[2 x i64]; 2]` spelled as
        // `[2 x [2 x i64]]` reads past the inner `]` rather than stopping at it.
        let e = {
            let b = s.as_bytes();
            let mut depth = 0i32;
            let mut found = None;
            for (i, &c) in b.iter().enumerate() {
                match c {
                    b'[' => depth += 1,
                    b']' => {
                        depth -= 1;
                        if depth == 0 {
                            found = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            found.ok_or("array type")?
        };
        let inner = &s[1..e];
        let mut it = inner.splitn(2, " x ");
        let n: u64 = it.next().unwrap_or("0").trim_ascii().parse().unwrap_or(0);
        let et = parse_type_full(it.next().unwrap_or("i8"))?;
        return Ok((Ty::Array(n, Box::new(et)), &s[e+1..]));
    }
    if s.starts_with('%') {
        let name = s[1..].split(|c: char| !(c.is_ascii_alphanumeric()||c=='_'||c=='.')).next().unwrap_or("");
        // named types may be quoted? not in this emitter
        return Ok((Ty::Named(name.to_string()), &s[1+name.len()..]));
    }
    let end = s.find(|c: char| !c.is_ascii_alphanumeric()).unwrap_or(s.len());
    let (word, rest) = s.split_at(end);
    let ty = match word {
        "void" => Ty::Void, "ptr" => Ty::Ptr, "float" => Ty::Float, "double" => Ty::Double,
        "i1" => Ty::I1, "i8" => Ty::I8, "i16" => Ty::I16, "i32" => Ty::I32, "i64" => Ty::I64, "i128" => Ty::I128,
        "half" => Ty::I16, // not expected
        "" => return Err(format!("bad type at '{s}'")),
        other => return Err(format!("unknown type {other} in {s:?}")),
    };
    Ok((ty, rest))
}
fn find_matching_brace(s: &str) -> Option<usize> {
    let b=s.as_bytes(); let mut d=0i32;
    for (i,&c) in b.iter().enumerate() { match c as char { '{' => d+=1, '}' => { d-=1; if d==0 { return Some(i); } }, _=>{} } }
    None
}

// ================= lowering =================
pub const GP_INT: [u32;6] = [RDI, RSI, RDX, RCX, R8, R9];
pub struct FnCtx<'a> {
    pub asm: &'a mut Asm,
    pub layouts: &'a Layouts,
    pub slots: FxHashMap<String, i32>, // var -> rbp offset (negative)
    pub slot_ty: FxHashMap<String, Ty>,
    // Reserved frame region for the prologue: the hidden sret pointer slot
    // and the incoming-GP / incoming-xmm register snapshots. These are read
    // by the prologue (and `sret_off` by every aggregate return), so they
    // keep their own slots ahead of the temp pool and no `__ntmpN` temp —
    // including `__ntmp0` — can ever alias them.
    pub sret_reserved: i32,
    pub snap_gp: [i32; 6],
    pub snap_xmm: [i32; 8],
    pub frame_size: i32,
    pub is_main: bool,
    pub sret_off: Option<i32>, // rbp offset where hidden sret ptr stored (for ret agg)
    pub ret_ty: Ty,
    pub label_prefix: String, // fn name sanitized unique per fn
    pub tmp_counter: u32,
    pub label_counter: u32,
    // varargs/external knowledge
    pub declares: &'a FxHashMap<&'a str, &'a Declare>,
    pub defines_sig: &'a FxHashMap<&'a str, (&'a Ty, Vec<&'a Ty>, bool)>, // name -> (ret, params, variadic)
    pub globals_set: &'a FxHashSet<&'a str>,
    /// The globals this object itself defines. A shared object reads every other
    /// one through the global offset table: the loader may place a symbol the
    /// artifact does not define anywhere, so a PC-relative reference to it is a
    /// relocation `ld` refuses in a shared object.
    pub defined_globals: &'a FxHashSet<&'a str>,
    /// Whether the artifact is a shared object (`--crate-type dylib`, `cdylib` or
    /// `proc-macro`). An executable may address any symbol PC-relatively, and does.
    pub shared: bool,
    pub phi_map: FxHashMap<String, Vec<(String, Ty, Vec<(Operand,String)>)>>,
    pub cur_block: String,
    pub alloca_vars: FxHashSet<&'a str>,
    // The most bytes each `__ntmpN` slot has had materialized into it. The pool
    // is laid out from what the slots actually hold, not from the widest type in
    // the function: an array of ten thousand words through one temp would
    // otherwise put eighty kilobytes behind every slot the function has.
    //
    // Indexed by the temp's own number, and `tmp_slot` beside it holds the frame
    // offset the pool reserved: a temp is minted from a counter, so its number
    // *is* its pool index and neither needs a map entry or a formatted name.
    pub tmp_sizes: Vec<u64>,
    pub tmp_slot: Vec<i32>,
}

/// A `__ntmpN` name, written into a fixed buffer.
///
/// The name a temp is addressed by is `"__ntmp"` and its number, and the number
/// is the pool index: formatting it into a `String` heap-allocated the name,
/// then threw it away, for every temp in every function. This holds the same
/// characters on the stack so the call sites that want `&str` still get one.
#[derive(Clone, Copy)]
pub struct TempName {
    buf: [u8; 24],
    len: usize,
}

impl TempName {
    pub fn new(id: u32) -> Self {
        const PREFIX: &[u8] = b"__ntmp";
        let mut buf = [0u8; 24];
        buf[..PREFIX.len()].copy_from_slice(PREFIX);
        let mut digits = [0u8; 10];
        let mut d = 0usize;
        let mut n = id;
        loop {
            digits[d] = b'0' + (n % 10) as u8;
            d += 1;
            n /= 10;
            if n == 0 { break; }
        }
        for k in 0..d { buf[PREFIX.len() + k] = digits[d - 1 - k]; }
        TempName { buf, len: PREFIX.len() + d }
    }
    pub fn as_str(&self) -> &str { std::str::from_utf8(&self.buf[..self.len]).unwrap_or("__ntmp") }
}
impl<'a> FnCtx<'a> {
    pub fn sz(&self, t: &Ty) -> u64 { let mut s=Vec::new(); self.layouts.size_align(t,&mut s).0 }
    pub fn al(&self, t: &Ty) -> u64 { let mut s=Vec::new(); self.layouts.size_align(t,&mut s).1 }
    pub fn slot(&self, name: &str) -> i32 {
        if let Some(rest) = name.strip_prefix("__ntmp") {
            // A temp past the pool is the counting pass discovering the body
            // needs more slots than the pool it was laid out with: that pass's
            // code is discarded, and the second pass lays out a pool that fits.
            // Zero is the same answer the map gave before it existed.
            if let Ok(n) = rest.parse::<u32>() { return self.tmp_slot.get(n as usize).copied().unwrap_or(0); }
        }
        *self.slots.get(name).unwrap_or(&0)
    }
    pub fn tmp(&mut self) -> String { let n = self.tmp_counter; self.tmp_counter+=1; ntmp(n) }
    pub fn tmp_id(&mut self) -> u32 { let n = self.tmp_counter; self.tmp_counter += 1; n }
    pub fn tmp_name(&self, id: u32) -> String { ntmp(id) }
    pub fn tmp_off(&self, id: u32) -> i32 { self.tmp_slot.get(id as usize).copied().unwrap_or(0) }
    pub fn fresh_label(&mut self) -> String {
        self.label_counter+=1;
        let mut out = String::with_capacity(self.label_prefix.len() + 12);
        out.push_str(&self.label_prefix);
        out.push_str(".L");
        crate::irwrite::dec(&mut out, self.label_counter as u64);
        out
    }
    pub fn is_agg(&self, t: &Ty) -> bool {
        match t { Ty::Void => false, Ty::Float|Ty::Double => false, Ty::Ptr => false,
            Ty::I1|Ty::I8|Ty::I16|Ty::I32|Ty::I64 => false,
            Ty::I128 => true,
            _ => self.sz(t) > 8 || matches!(t, Ty::Struct(_)|Ty::Array(..)|Ty::Named(_)|Ty::EmptyStruct) && self.sz(t)>8,
        }
    }
    pub fn is_scalar8(&self, t: &Ty) -> bool { !t.is_float() && !self.is_agg(t) && !matches!(t, Ty::Void) }
    // load operand value into RAX (int/ptr/bool) or XMM0 (float); aggregates: lea dest slot addr into RAX (caller handles copy)
    // For Var aggregate: returns address in RAX.
    pub fn load_val(&mut self, op: &Operand, ty: &Ty) {
        match ty {
            Ty::Float => { match op { Operand::Var(v) => { let o=self.slot(v); self.asm.movss_xmm_mem(0, Mem::BaseDisp(RBP,o)); }, Operand::Float(f) => { self.load_f32_imm(*f as f32); }, _ => { self.asm.xorps(0,0); } } return; }
            Ty::Double => { match op { Operand::Var(v) => { let o=self.slot(v); self.asm.movsd_xmm_mem(0, Mem::BaseDisp(RBP,o)); }, Operand::Float(f) => { self.load_f64_imm(*f); }, _ => { self.asm.xorps(0,0); } } return; }
            _ => {}
        }
        if self.is_agg(ty) {
            match op {
                Operand::Var(v) => { let o=self.slot(v); self.asm.lea_r64_mem(RAX, Mem::BaseDisp(RBP,o)); }
                Operand::Global(g) => { self.global_addr(RAX, g); }
                Operand::StructLit(fields) => { // materialize into a temp slot handled by caller via store_val; here: build in scratch slot
                    // caller should use store_to_slot; fallback: zero rax
                    self.asm.xor_eax_eax();
                    let _=fields;
                }
                _ => { self.asm.xor_eax_eax(); }
            }
            return;
        }
        match op {
            Operand::Var(v) => {
                let o = self.slot(v);
                if matches!(ty, Ty::Ptr) && self.alloca_vars.contains(v.as_str()) { self.asm.lea_r64_mem(RAX, Mem::BaseDisp(RBP,o)); return; }
                let m = Mem::BaseDisp(RBP,o);
                match ty {
                    Ty::I1|Ty::I8 => { self.asm.mov_r8_mem(RAX, m); self.asm.movzx_r64_r8(RAX, RAX); }
                    Ty::I16 => { self.asm.mov_r16_mem(RAX, m); self.asm.movzx_r64_r16(RAX, RAX); }
                    Ty::I32 => { self.asm.mov_r32_mem(RAX, m); } // zero-extends
                    _ => { self.asm.mov_r64_mem(RAX, m); }
                }
            }
            // An immediate is loaded at its own type's width, exactly as a
            // variable of that type is: a narrow load zero-extends, so an `i32`
            // pattern's `-1` has to arrive as `4294967295` and not as a
            // sign-extended `-1`, or `icmp eq i32 %x, -1` compares two values
            // that differ in the high half and answers false for every `-1`.
            // The low bits are what a store of a narrow type keeps, so masking
            // changes no arithmetic result; a signed predicate sign-extends both
            // sides itself, after this.
            Operand::Int(v) => self.load_imm64(narrow_immediate(ty, *v)),
            Operand::UInt(v) => self.load_imm64(*v as u64),
            Operand::Bool(b) => self.load_imm64(if *b {1} else {0}),
            Operand::Null => self.load_imm64(0),
            Operand::Global(g) => { self.global_addr(RAX, g); }
            Operand::Undef|Operand::Poison|Operand::ZeroInit => self.load_imm64(0),
            Operand::Float(f) => { // int context from float bits (bitcast-ish fallback)
                if matches!(ty, Ty::I64) { self.load_imm64(f.to_bits()); } else { self.load_imm64(*f as i64 as u64); }
            }
            Operand::ConstExpr(ce) => { let v=self.eval_constexpr(ce); self.load_imm64(v as u64); }
            Operand::StructLit(_) => self.load_imm64(0),
        }
    }
    pub fn load_imm64(&mut self, v: u64) {
        if v == 0 { self.asm.xor_eax_eax(); return; }
        if v <= 0x7fffffff { self.asm.mov_r32_imm32(RAX, v as i32); return; }
        if v <= 0xffffffff { self.asm.mov_r32_imm32(RAX, v as i32); return; }
        self.asm.mov_r64_imm64(RAX, v);
    }
    pub fn load_f64_imm(&mut self, f: f64) {
        // store bits via rax then movq xmm0, rax
        self.load_imm64(f.to_bits());
        self.asm.movq_xmm_r64b(0, RAX);
    }
    pub fn load_f32_imm(&mut self, f: f32) {
        self.asm.mov_r32_imm32(RAX, f.to_bits() as i32);
        // movss xmm0, eax: F3 0F 6E C0 (movd xmm, r32). Emit raw with correct REX handling for rax only.
        self.asm.raw(&[0x66, 0x0F, 0x6E, 0xC0]);
    }
    pub fn eval_constexpr(&self, ce: &ConstExpr) -> i128 {
        match ce {
            ConstExpr::PtrToInt(inner) => self.eval_constexpr(inner),
            ConstExpr::Gep(ty, _, idxs) => {
                // gep (ty, ptr null, idx0, idx1...) size = offset of element/field
                let off = self.gep_offset(ty, idxs);
                off as i128
            }
        }
    }
    // gep offset for constexpr: first idx selects element of ty (null base), rest walk
    pub fn gep_offset(&self, base_ty: &Ty, idxs: &[i128]) -> u64 {
        if idxs.is_empty() { return 0; }
        // idx0 * size(base_ty)
        let mut off = (idxs[0] as i64 as u64 as u128 * self.sz(base_ty) as u128) as u64;
        let mut cur = base_ty.clone();
        for &ix in &idxs[1..] {
            match &cur {
                Ty::Struct(fields) => { let (fo, ft) = self.layouts.field_offset(&Ty::Struct(fields.clone()), ix as u32); off += fo; cur = ft; }
                Ty::Named(n) => { let inner = self.layouts.named.get(n).cloned().unwrap_or(Ty::Struct(vec![])); let (fo, ft) = self.layouts.field_offset(&inner, ix as u32); off += fo; cur = ft; }
                Ty::Array(_, e) => { off += (ix as i64 as u64) * self.sz(e); cur = (**e).clone(); }
                _ => {}
            }
        }
        off
    }
    pub fn store_rax_to_slot(&mut self, slot_name: &str, ty: &Ty) {
        let o = self.slot(slot_name);
        let m = Mem::BaseDisp(RBP,o);
        match ty {
            Ty::I1|Ty::I8 => self.asm.mov_mem_r8(m, RAX),
            Ty::I16 => self.asm.mov_mem_r16(m, RAX),
            Ty::I32 => self.asm.mov_mem_r32(m, RAX),
            Ty::Float|Ty::Double => { /* xmm0 holds */ self.store_xmm0_to_slot(slot_name, ty); }
            Ty::I128 => { self.asm.mov_mem_r64(m, RAX); self.asm.mov_r64_r64(RDX, RAX); /* caller handles hi separately */ }
            _ => self.asm.mov_mem_r64(m, RAX),
        }
    }
    /// Load a value of `ty` from an address the emitter was handed — a heap
    /// element, an array member, a field — into RAX, zero-extended, reading
    /// exactly the bytes the type occupies.
    ///
    /// A value wider than a word is an aggregate and is copied byte-wise before
    /// it reaches here, so everything below is at most eight bytes: 1, 2, 4 and 8
    /// are one instruction, and the widths between them are a pair of narrower
    /// reads ORed into their places.
    ///
    /// The width was a word for every type that is not one of the four integer
    /// scalars, and that is wrong wherever the address is not a frame slot: the
    /// element read of a `for` over a `Vec` of a one-byte struct is one byte at
    /// stride one, and a word read there takes seven bytes of the elements after
    /// it (BUST-687). The frame hides the same shape — a slot is never narrower
    /// than eight bytes, so a word read of a four-byte struct stays inside its
    /// own slot — which is why only the address-taking loads need this.
    pub fn load_value_from_address(&mut self, ty: &Ty, m: Mem) {
        let sz = self.sz(ty);
        if sz >= 8 {
            self.asm.mov_r64_mem(RAX, m);
            return;
        }
        if sz == 0 {
            self.asm.xor_eax_eax();
            return;
        }
        let mut off = 0;
        while off < sz {
            let rem = sz - off;
            let at = mem_plus(&m, off as i32);
            let n = match rem >= 4 {
                true => 4,
                false => match rem >= 2 {
                    true => 2,
                    false => 1,
                },
            };
            // The first read lands in RAX; every later one lands in RDX, is
            // shifted to its own byte position, and ORs in: the value is little
            // endian, so the low read is the low bits.
            let reg = match off == 0 {
                true => RAX,
                false => RDX,
            };
            match n {
                4 => self.asm.mov_r32_mem(reg, at),
                2 => {
                    self.asm.mov_r16_mem(reg, at);
                    self.asm.movzx_r64_r16(reg, reg);
                }
                _ => {
                    self.asm.mov_r8_mem(reg, at);
                    self.asm.movzx_r64_r8(reg, reg);
                }
            }
            if off > 0 {
                self.asm.shl_r64_imm(RDX, (8 * off) as u8);
                self.asm.or_r64_r64(RAX, RDX);
            }
            off += n;
        }
    }
    pub fn store_xmm0_to_slot(&mut self, slot_name: &str, ty: &Ty) {
        let o = self.slot(slot_name);
        match ty { Ty::Float => self.asm.movss_mem_xmm(Mem::BaseDisp(RBP,o), 0), _ => self.asm.movsd_mem_xmm(Mem::BaseDisp(RBP,o), 0) }
    }
    pub fn store_xmm0_to_mem(&mut self, m: Mem, ty: &Ty) {
        match ty { Ty::Float => self.asm.movss_mem_xmm(m, 0), _ => self.asm.movsd_mem_xmm(m, 0) }
    }
    pub fn load_xmm0_from_mem(&mut self, m: Mem, ty: &Ty) {
        match ty { Ty::Float => self.asm.movss_xmm_mem(0, m), _ => self.asm.movsd_xmm_mem(0, m) }
    }
    // memcpy RAX=dst RDX=src RCX=len using rep movsb (clobbers rdi,rsi,rcx)
    pub fn emit_memcpy_regs(&mut self) {
        self.asm.mov_r64_r64(RDI, RAX);
        self.asm.mov_r64_r64(RSI, RDX);
        self.asm.raw(&[0xF3, 0xA4]); // rep movsb
    }
    // copy aggregate src slot/addr in RSI(reg code as variable holds?) -> dst addr RDI, size RCX: caller sets regs
    pub fn copy_mem(&mut self, dst_reg: u32, src_reg: u32, size: u64) {
        // preserve size in r11
        self.asm.mov_r64_imm32(R11, size as i32);
        self.copy_mem_dyn(dst_reg, src_reg);
    }
    pub fn copy_mem_dyn(&mut self, dst_reg: u32, src_reg: u32) {
        self.mov_to_reg(RDI, dst_reg);
        self.mov_to_reg(RSI, src_reg);
        // RCX already = size (caller sets) in dyn version
        self.asm.raw(&[0xF3, 0xA4]);
    }
    pub fn mov_to_reg(&mut self, dst: u32, src: u32) { if dst != src { self.asm.mov_r64_r64(dst, src); } }
    // materialize operand (any ty) into slot `dest` (already allocated), via rax/xmm0 or memcpy
    pub fn materialize_to_slot(&mut self, dest: &str, ty: &Ty, op: &Operand) -> Result<(), String> {
        self.note_tmp_size(dest, ty);
        // A 128-bit value is one of the aggregates (sixteen bytes), so it is
        // matched before that branch: its operands are read as a low/high pair,
        // and a constant is a value, not a pointer that `load_val` would zero.
        if matches!(ty, Ty::I128) {
            match op {
                Operand::Var(v) => { let so=self.slot(v); self.asm.mov_r64_mem(RDX, Mem::BaseDisp(RBP,so+8)); self.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,so)); }
                Operand::Global(g) => { self.global_addr(RAX, g); self.asm.mov_r64_r64(R11, RAX); self.asm.mov_r64_mem(RAX, Mem::Base(R11)); self.asm.mov_r64_mem(RDX, Mem::BaseDisp(R11, 8)); }
                Operand::Undef|Operand::Poison|Operand::ZeroInit|Operand::Null => { self.asm.xor_eax_eax(); self.asm.xor_r64_r64(RDX, RDX); }
                Operand::Int(x) => { self.asm.mov_r64_imm64(RAX, *x as u64); self.asm.mov_r64_imm64(RDX, (*x >> 64) as u64); }
                Operand::UInt(x) => { self.asm.mov_r64_imm64(RAX, *x as u64); self.asm.mov_r64_imm64(RDX, (*x >> 64) as u64); }
                _ => { self.load_val(op, &Ty::I64); self.asm.mov_r64_r64(RDX, RAX); self.asm.cmp_r64_imm32(RAX, 0); let l1=self.fresh_label(); let l2=self.fresh_label(); self.asm.jcc_label(cc_ge(), &l1); self.asm.mov_r64_imm64(RDX, u64::MAX); self.asm.jmp_label(&l2); self.asm.label(&l1); self.asm.mov_r64_imm32(RDX,0); self.asm.label(&l2); }
            }
            let doff=self.slot(dest);
            self.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff), RAX);
            self.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff+8), RDX);
            return Ok(());
        }
        if self.is_agg(ty) {
            let dsz = self.sz(ty);
            match op {
                Operand::Var(v) => {
                    let so = self.slot(v); let doff = self.slot(dest);
                    self.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,doff));
                    self.asm.lea_r64_mem(RSI, Mem::BaseDisp(RBP,so));
                    self.asm.mov_r64_imm32(RCX, dsz as i32);
                    self.asm.raw(&[0xF3,0xA4]);
                    return Ok(());
                }
                Operand::ZeroInit|Operand::Undef|Operand::Poison => {
                    let doff=self.slot(dest);
                    self.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,doff));
                    self.asm.xor_eax_eax();
                    // every byte of the value, not just its eight-byte pieces: a
                    // twelve-byte struct is eight and four, and the four is a byte
                    // of the value as much as the eight is.
                    let mut left = dsz as i64;
                    while left > 0 {
                        let chunk = if left >= 8 { 8 } else if left >= 4 { 4 } else if left >= 2 { 2 } else { 1 };
                        match chunk {
                            8 => self.asm.mov_mem_r64(Mem::BaseIdxDisp(RDI, RAX, 0), RAX),
                            4 => self.asm.mov_mem_r32(Mem::BaseIdxDisp(RDI, RAX, 0), RAX),
                            2 => self.asm.mov_mem_r16(Mem::BaseIdxDisp(RDI, RAX, 0), RAX),
                            _ => self.asm.mov_mem_r8(Mem::BaseIdxDisp(RDI, RAX, 0), RAX),
                        }
                        self.asm.add_r64_imm32(RDI, chunk as i32);
                        left -= chunk;
                    }
                    return Ok(());
                }
                Operand::StructLit(fields) => {
                    // zero dest then fill fields by offset
                    self.materialize_to_slot(dest, ty, &Operand::ZeroInit)?;
                    self.fill_struct_fields(dest, ty, fields)?;
                    return Ok(());
                }
                Operand::Global(g) => {
                    // pointer-to-global aggregate value: load its address then memcpy size bytes
                    let doff=self.slot(dest);
                    self.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,doff));
                    self.global_addr(RSI, g);
                    self.asm.mov_r64_imm32(RCX, dsz as i32);
                    self.asm.raw(&[0xF3,0xA4]);
                    return Ok(());
                }
                _ => {
                    // scalar in rax/xmm: store low bytes
                    self.load_val(op, ty);
                    let doff=self.slot(dest);
                    if ty.is_float() { self.store_xmm0_to_slot(dest, ty); } else { self.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff), RAX); }
                    return Ok(());
                }
            }
        }
        if ty.is_float() {
            self.load_val(op, ty); // xmm0
            self.store_xmm0_to_slot(dest, ty);
            return Ok(());
        }
        self.load_val(op, ty);
        self.store_rax_to_slot(dest, ty);
        Ok(())
    }
    pub fn fill_struct_fields(&mut self, dest: &str, ty: &Ty, fields: &[(Ty, Operand)]) -> Result<(), String> {
        let doff = self.slot(dest);
        // field types from `ty` resolution
        let field_tys = self.struct_field_tys(ty);
        for (i, (fty, fop)) in fields.iter().enumerate() {
            let fty2 = field_tys.get(i).cloned().unwrap_or_else(|| fty.clone());
            let (fo, _) = self.field_offset_of(ty, i as u32);
            // materialize field into a temp slot then memcpy fo.. 
            if copies_by_bytes(&fty2) {
                let tmp = TempName::new(self.tmp_id()); let toff = self.alloc_tmp_slot(tmp.as_str(), &fty2);
                self.materialize_to_slot(tmp.as_str(), &fty2, fop)?;
                self.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP, doff + fo as i32));
                self.asm.lea_r64_mem(RSI, Mem::BaseDisp(RBP, toff));
                self.asm.mov_r64_imm32(RCX, self.sz(&fty2) as i32);
                self.asm.raw(&[0xF3,0xA4]);
            } else if fty2.is_float() {
                self.load_val(fop, &fty2);
                let m = Mem::BaseDisp(RBP, doff + fo as i32);
                self.store_xmm0_to_mem(m, &fty2);
            } else {
                self.load_val(fop, &fty2);
                let m = Mem::BaseDisp(RBP, doff + fo as i32);
                match fty2 { Ty::I1|Ty::I8 => self.asm.mov_mem_r8(m, RAX), Ty::I16 => self.asm.mov_mem_r16(m, RAX), Ty::I32 => self.asm.mov_mem_r32(m, RAX), _ => self.asm.mov_mem_r64(m, RAX) }
            }
        }
        Ok(())
    }
    pub fn struct_field_tys(&self, ty: &Ty) -> Vec<Ty> {
        match ty {
            Ty::Struct(f) => f.clone(),
            Ty::Named(n) => match self.layouts.named.get(n) { Some(Ty::Struct(f)) => f.clone(), Some(other) => self.struct_field_tys(other), None => vec![] },
            Ty::Array(_, e) => vec![(**e).clone()],
            _ => vec![],
        }
    }
    pub fn field_offset_of(&self, ty: &Ty, idx: u32) -> (u64, Ty) { self.layouts.field_offset(ty, idx) }
    // `__ntmpN` slots are laid out by the counting pass from the widest value each
    // one ever holds, so every write into one says how wide that value is.
    fn note_tmp_size(&mut self, dest: &str, ty: &Ty) {
        if let Some(n) = dest.strip_prefix("__ntmp").and_then(|s| s.parse::<u32>().ok()) {
            self.note_tmp_size_at(n, ty);
        }
    }
    fn note_tmp_size_at(&mut self, id: u32, ty: &Ty) {
        let need = self.sz(ty).max(8);
        if self.tmp_sizes.len() <= id as usize { self.tmp_sizes.resize(id as usize + 1, 0); }
        let e = &mut self.tmp_sizes[id as usize];
        if need > *e { *e = need; }
    }
    pub fn alloc_tmp_slot(&mut self, name: &str, ty: &Ty) -> i32 {
        self.note_tmp_size(name, ty);
        // The pool is laid out before the body is lowered, so a temp's offset is
        // already reserved; `slot` reads it straight out of the pool vector.
        self.slot(name)
    }
    // ---- value helpers ----
    pub fn load_operand_to_reg(&mut self, op: &Operand, ty: &Ty, reg: u32) {
        // load scalar into arbitrary GP reg (not rax-special)
        if reg == RAX { self.load_val(op, ty); return; }
        self.load_val(op, ty);
        self.mov_to_reg(reg, RAX);
    }
    pub fn load_ptr_operand(&mut self, op: &Operand) -> Result<(), String> {
        match op {
            Operand::Var(v) => { let o=self.slot(v); if self.alloca_vars.contains(v.as_str()) { self.asm.lea_r64_mem(RAX, Mem::BaseDisp(RBP,o)); } else { self.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,o)); } Ok(()) }
            Operand::Global(g) => { self.global_addr(RAX, g); Ok(()) }
            Operand::Null => { self.load_imm64(0); Ok(()) }
            Operand::Int(v) => { self.load_imm64(*v as u64); Ok(()) }
            Operand::UInt(v) => { self.load_imm64(*v as u64); Ok(()) }
            _ => Err(format!("not a pointer operand: {op:?}")),
        }
    }
    pub fn width_mask_reg(&mut self, ty: &Ty, reg: u32) {
        // zero-extend/mask reg to width (for i1/i8/i16/i32 values kept in 64-bit reg)
        match ty {
            Ty::I1 => self.asm.and_r64_imm32(reg, 1),
            Ty::I8 => { /* movzx from al */ if reg==RAX { self.asm.movzx_r64_r8(RAX,RAX); } else { self.asm.mov_r64_r64(R11, reg); self.asm.movzx_r64_r8(R11,R11); self.mov_to_reg(reg,R11); } }
            Ty::I16 => { if reg==RAX { self.asm.movzx_r64_r16(RAX,RAX); } else { self.asm.movzx_r64_r16(reg, reg); } }
            Ty::I32 => { if reg!=RAX { self.asm.mov_r32_mem(reg, Mem::Base(reg)); } }
            _ => {}
        }
    }
}

// ================= module self-check =================
/// Refuse a store wider than the storage it writes through.
///
/// A store wider than the storage its pointer names is a wrong program that runs
/// silently: `store i64 %v, ptr %l` where `%l` holds an `i32` writes four bytes
/// past the value the source has, and the number the program prints is whatever
/// lived there. It is the shape behind three of this campaign's silent wrong
/// answers — `f32::to_bits` stored as `i64` into an `i32`, an `i32` into a
/// one-byte struct, an eight-byte word into a one-byte array element.
///
/// This is a self-check on the emitter, not on the program: the module it reads
/// is one this compiler just produced, so a store that does not fit names a bug
/// here rather than a program to refuse. It reads the `Module` itself — an
/// alloca's own type, a `getelementptr`'s result type and the store's value type
/// are all in hand — so no text has to be written, scanned or parsed to ask the
/// question, and it asks it of a directly built module exactly as of a parsed one.
///
/// A destination the module does not size is skipped, never guessed at: a global's
/// storage is another module's, and a byte cursor (`getelementptr i8, ptr %buf`)
/// names an offset rather than a destination — a wide store through either is how
/// the emitter writes into a buffer.
pub fn check_store_widths(module: &Module) -> Result<(), String> {
    /// Record what one pointer names. One body may size one name two ways — an
    /// alloca in `entry` and a `getelementptr` over it later — and a name with
    /// two sizes cannot be followed, so it becomes unknown rather than whichever
    /// assignment came last.
    fn record<'a>(
        pointee: &mut FxHashMap<&'a str, Option<u64>>,
        unknown: &mut FxHashSet<&'a str>,
        name: &'a str,
        size: Option<u64>,
    ) {
        if unknown.contains(name) {
            return;
        }
        match pointee.get(name) {
            Some(seen) if *seen == size => {}
            Some(_) => {
                unknown.insert(name);
                pointee.insert(name, None);
            }
            None => {
                pointee.insert(name, size);
            }
        }
    }

    /// The index a projection names, when it is a constant: only a constant
    /// projects to a field this check can follow.
    fn constant_index(op: &Operand) -> Option<u64> {
        match op {
            Operand::Int(v) if *v >= 0 => Some(*v as u64),
            Operand::UInt(v) => Some(*v as u64),
            _ => None,
        }
    }

    let named = &module.named;
    // One body at a time. Every body's temps start again at zero — `%g1` is a
    // `Vec` glue's field cursor and, in the next glue, the pointer a `Box` hands
    // its pointee — so a name sizes the storage the body that minted it wrote,
    // and nothing else. Read module-wide, two bodies that agree on a name but not
    // on what it holds answer for each other, and a store that fits its own
    // destination reads as an overflow of a stranger's slot.
    for def in &module.defines {
        let mut pointee: FxHashMap<&str, Option<u64>> = FxHashMap::default();
        let mut unknown: FxHashSet<&str> = FxHashSet::default();
        for block in &def.blocks {
            for instr in &block.instrs {
                match instr {
                    // An alloca's own size is the whole object, so a store wider
                    // than it writes past the object however narrow its element
                    // type looks.
                    Instr::Alloca { dest, ty } => {
                        record(&mut pointee, &mut unknown, dest, module_type_size(ty, named));
                    }
                    Instr::Gep { dest, ty, indices, .. } => {
                        if !is_aggregate_ty(ty) {
                            record(&mut pointee, &mut unknown, dest, None);
                            continue;
                        }
                        let mut walked = ty;
                        let mut judged = None;
                        // The base operand and the first index scale the whole
                        // object — `[3 x T], ptr %c, i64 0, i64 2` — and every
                        // index after those projects into it.
                        for (_, index) in indices.iter().skip(1) {
                            let Some(value) = constant_index(index) else { break };
                            let inner = match walked {
                                Ty::Named(name) => match named.get(name) {
                                    Some(inner) => inner,
                                    None => break,
                                },
                                other => other,
                            };
                            match inner {
                                Ty::Array(_, elem) => {
                                    walked = elem;
                                    // An array of bytes is storage the emitter
                                    // addresses by offset; its element is not a
                                    // declared field, so it is left alone. An
                                    // array of aggregates is each element's own
                                    // value.
                                    judged = is_aggregate_ty(elem)
                                        .then(|| module_type_size(elem, named))
                                        .flatten();
                                }
                                Ty::Struct(members) => {
                                    let Some(member) = members.get(value as usize) else { break };
                                    walked = member;
                                    judged = module_type_size(member, named);
                                }
                                _ => break,
                            }
                        }
                        record(&mut pointee, &mut unknown, dest, judged);
                    }
                    _ => {}
                }
            }
        }
        for block in &def.blocks {
            for instr in &block.instrs {
                let Instr::Store { ty, dst: Operand::Var(dest), .. } = instr else { continue };
                let Some(Some(dest_size)) = pointee.get(dest.as_str()) else { continue };
                let Some(value_size) = module_type_size(ty, named) else { continue };
                if value_size > *dest_size {
                    return Err(format!(
                        "a store of {value_size} bytes into a {dest_size}-byte destination (%{dest}): `{}` is wider than the `%{dest}` it is stored through",
                        llvm_name(ty)
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Whether a type is one whose element or member this check sizes: an array, a
/// struct, or a named row. Scalars are not, and neither is `ptr`.
fn is_aggregate_ty(ty: &Ty) -> bool {
    matches!(ty, Ty::Array(..) | Ty::Struct(..) | Ty::Named(..))
}

/// The bytes a module type occupies, by the arithmetic the emitter's own offsets
/// use: a struct is the sum of its members and an array its element's size times
/// its count. `None` is "the module does not state it" — a named row it never
/// defines — never zero, so an unknown destination is skipped, not compared.
fn module_type_size(ty: &Ty, named: &FxHashMap<String, Ty>) -> Option<u64> {
    match ty {
        Ty::Void | Ty::EmptyStruct => Some(0),
        Ty::I1 | Ty::I8 => Some(1),
        Ty::I16 => Some(2),
        Ty::I32 | Ty::Float => Some(4),
        Ty::I64 | Ty::Double | Ty::Ptr => Some(8),
        Ty::I128 => Some(16),
        Ty::Array(count, elem) => Some(count * module_type_size(elem, named)?),
        Ty::Struct(members) => {
            let mut total = 0u64;
            for member in members {
                total += module_type_size(member, named)?;
            }
            Some(total)
        }
        Ty::Named(name) => module_type_size(named.get(name)?, named),
    }
}

/// The module type's LLVM spelling, for the refusal above.
fn llvm_name(ty: &Ty) -> String {
    match ty {
        Ty::Void => "void".to_owned(),
        Ty::I1 => "i1".to_owned(),
        Ty::I8 => "i8".to_owned(),
        Ty::I16 => "i16".to_owned(),
        Ty::I32 => "i32".to_owned(),
        Ty::I64 => "i64".to_owned(),
        Ty::I128 => "i128".to_owned(),
        Ty::Ptr => "ptr".to_owned(),
        Ty::Float => "float".to_owned(),
        Ty::Double => "double".to_owned(),
        Ty::Named(name) => { let mut out = String::with_capacity(name.len() + 1); out.push('%'); out.push_str(name); out }
        Ty::Struct(members) => {
            let mut out = String::from("{ ");
            for (at, member) in members.iter().enumerate() {
                if at > 0 { out.push_str(", "); }
                out.push_str(&llvm_name(member));
            }
            out.push_str(" }");
            out
        }
        Ty::Array(count, elem) => {
            let text = llvm_name(elem);
            let mut out = String::with_capacity(text.len() + 12);
            out.push('[');
            crate::irwrite::dec(&mut out, *count as u64);
            out.push_str(" x ");
            out.push_str(&text);
            out.push(']');
            out
        }
        Ty::EmptyStruct => "{}".to_owned(),
    }
}

#[cfg(test)]
mod store_width_tests {
    use super::{check_store_widths, parse_module, Module};

    /// The module these programs build, read the way the consumer reads one:
    /// the check is asked of structures, so the text is only how the test states
    /// a shape.
    fn module(ir: &str) -> Module {
        parse_module(ir).expect("the test's module parses")
    }

    /// A one-byte struct, so an element and a member are both one byte wide.
    const ROWS: &str = "%adt0 = type { i8 }\n";

    #[test]
    fn an_i64_into_an_i32_alloca_is_refused() {
        let ir = format!("{ROWS}define void @f() {{\n  %a = alloca i32\n  store i64 7, ptr %a\n  ret void\n}}");
        let error = check_store_widths(&module(&ir)).expect_err("an eight-byte store into four bytes must be refused");
        assert!(error.contains("8 bytes into a 4-byte destination (%a)"), "{error}");
        assert!(error.contains("i64"), "{error}");
    }

    #[test]
    fn an_i32_into_a_one_byte_struct_is_refused() {
        let ir = format!("{ROWS}define void @f() {{\n  %b = alloca %adt0\n  store i32 7, ptr %b\n  ret void\n}}");
        let error = check_store_widths(&module(&ir)).expect_err("four bytes into one must be refused");
        assert!(error.contains("4 bytes into a 1-byte destination (%b)"), "{error}");
    }

    #[test]
    fn an_i64_into_a_one_byte_array_element_is_refused() {
        let ir = format!(
            "{ROWS}define void @f() {{\n  %c = alloca [3 x %adt0]\n  %g = getelementptr inbounds [3 x %adt0], ptr %c, i64 0, i64 2\n  store i64 7, ptr %g\n  ret void\n}}"
        );
        let error = check_store_widths(&module(&ir)).expect_err("a word into one array element must be refused");
        assert!(error.contains("8 bytes into a 1-byte destination (%g)"), "{error}");
    }

    #[test]
    fn a_store_at_its_own_width_is_left_alone() {
        let ir = format!(
            "{ROWS}define void @f() {{\n  %a = alloca i32\n  %b = alloca %adt0\n  %c = alloca [3 x %adt0]\n  %g = getelementptr inbounds [3 x %adt0], ptr %c, i64 0, i64 2\n  store i32 7, ptr %a\n  store i8 1, ptr %b\n  store %adt0 %v, ptr %g\n  ret void\n}}"
        );
        assert!(check_store_widths(&module(&ir)).is_ok(), "{:?}", check_store_widths(&module(&ir)));
    }

    #[test]
    fn a_narrower_store_into_a_wider_alloca_is_left_alone() {
        let ir = format!("{ROWS}define void @f() {{\n  %a = alloca i32\n  store i8 1, ptr %a\n  ret void\n}}");
        assert!(check_store_widths(&module(&ir)).is_ok());
    }

    #[test]
    fn a_destination_the_text_cannot_size_is_skipped() {
        // A global, and a byte pointer: neither says how wide its storage is, so
        // a store through one is judged by nothing rather than guessed at.
        let ir = format!(
            "{ROWS}@g = global i8 0\ndefine void @f() {{\n  %buf = alloca i8\n  %p = getelementptr inbounds i8, ptr %buf, i64 0\n  store i64 7, ptr @g\n  store i64 7, ptr %p\n  ret void\n}}"
        );
        assert!(check_store_widths(&module(&ir)).is_ok());
    }

    #[test]
    fn a_struct_field_is_sized_by_the_member_the_index_names() {
        // `%s = { i8, i32 }`, so field 1 is four bytes and field 0 is one.
        let ir = "define void @f() {\n  %s = alloca { i8, i32 }\n  %f0 = getelementptr inbounds { i8, i32 }, ptr %s, i64 0, i32 0\n  %f1 = getelementptr inbounds { i8, i32 }, ptr %s, i64 0, i32 1\n  store i8 1, ptr %f0\n  store i32 2, ptr %f1\n  store i64 3, ptr %f0\n  ret void\n}";
        let error = check_store_widths(&module(ir)).expect_err("a word into a one-byte field must be refused");
        assert!(error.contains("(%f0)"), "{error}");
    }

    #[test]
    fn a_name_two_bodies_share_is_sized_by_the_body_that_stored_through_it() {
        // Every body's temps start again at zero, so `%g1` is a field cursor in
        // one glue and, in the next, the pointer a `Box` hands its pointee. The
        // 24-byte store fits the string it zeroes; the eight-byte member was a
        // different variable in a different body, and answering for it refuses a
        // program rustc accepts.
        let ir = "define void @glue_v(ptr %p) {\n  %g1 = getelementptr inbounds { ptr, i64, i64 }, ptr %p, i32 0, i32 0\n  store ptr null, ptr %g1\n  ret void\n}\ndefine void @glue_box(ptr %p) {\n  %g2 = load ptr, ptr %p\n  store { ptr, i64, i64 } zeroinitializer, ptr %g2\n  store { ptr, i64, i64 } zeroinitializer, ptr %g1\n  ret void\n}";
        assert!(check_store_widths(&module(ir)).is_ok());
    }
}

// ================= per-function lowering =================
pub struct LoweredFn {
    pub code: Vec<u8>,
    pub relocs: Vec<Reloc>,
    pub func_size: u64,
    /// The frame this pass laid out: a re-laid-out pool moves it and nothing else
    /// outside the pool's own displacements.
    pub frame: i32,
    /// Where the prologue's `sub rsp, imm32` stored the frame, when it is one field.
    pub frame_imm: Option<u32>,
    /// Every disp32 field that addresses a pool slot, and the value in it.
    pub pool_fields: Vec<(u32, i32)>,
    /// The shallowest pool offset, so a field's slot can be read back out of it.
    pub pool_top: Option<i32>,
}

/// The counting pass's code with the pool re-laid out, for a body where that is
/// the whole of what a second pass would change.
///
/// `None` asks for the second pass, and is the honest answer for three cases: a
/// frame that reaches the page probe (its prologue is a loop whose *length* follows
/// the frame), a prologue that did not store its frame as one `imm32`, and an
/// operand that addresses a slot from anywhere but the slot's own first byte — the
/// last because two slots' cells can meet, and a field inside a cell is not a fact
/// this pass can tell from a field at the next slot's address.
fn relaid_pool(first: LoweredFn, pool: usize, sizes: &[u64], frame2: i32) -> Option<LoweredFn> {
    let top = first.pool_top?;
    let frame_imm = first.frame_imm?;
    if first.frame >= 4096 || frame2 >= 4096 { return None; }
    // The pass laid the pool at the floor: slot `i` sits at `-(base + 16*(i+1))`,
    // where `base` is everything the frame holds ahead of the pool.
    let base = -top - 16;
    let mut offsets = Vec::with_capacity(pool);
    let mut at = base as i64;
    for i in 0..pool {
        at += slot_bytes(sizes.get(i).copied().unwrap_or(0)) as i64;
        offsets.push(-at as i32);
    }
    let mut code = first.code;
    for (pos, d) in &first.pool_fields {
        let rel = -d - base;
        if rel <= 0 || rel % 16 != 0 { return None; }
        let slot = (rel / 16 - 1) as usize;
        let new = *offsets.get(slot)?;
        let at = *pos as usize;
        code.get_mut(at..at + 4)?.copy_from_slice(&new.to_le_bytes());
    }
    let at = frame_imm as usize;
    code.get_mut(at..at + 4)?.copy_from_slice(&frame2.to_le_bytes());
    Some(LoweredFn { code, frame: frame2, pool_fields: Vec::new(), ..first })
}

pub fn lower_define(def: &Define, layouts: &Layouts, declares: &FxHashMap<&str, &Declare>, defines_sig: &FxHashMap<&str,(&Ty,Vec<&Ty>,bool)>, globals_set: &FxHashSet<&str>, defined_globals: &FxHashSet<&str>, shared: bool) -> Result<LoweredFn, String> {
    // The temp pool's shape is only known once the body has been lowered — how
    // many temps it asks for and how wide each one is — and a body that outgrows
    // its pool would write past the frame into the saved registers. So lay the
    // body out once to learn both, then again with a pool that fits. The first
    // pass's code is discarded; only the count and the widths are kept.
    //
    // The first pass lays its pool out at TEMP_POOL_MIN slots of the floor
    // width, so when the second pass would lay out the same bytes of frame it
    // would also emit the same code — in that case the first pass *is* the
    // shipping pass and the redundant re-lowering (84% of the item pass's
    // lowering at `tier:10k`) is skipped. What decides it is the pool the second
    // pass would occupy, not the two facts that shape it; see `pool_bytes`.
    // Temps are numbered from 0 so the count is the pool size with no offset;
    // the prologue's snapshot/sret slots live in a reserved region ahead of the
    // pool, never inside it.
    let (first, needed, sizes) = lower_define_pass(def, layouts, declares, defines_sig, globals_set, defined_globals, shared, TEMP_POOL_MIN, &[])?;
    // The second pass asks for `needed` slots at the widths the body materialized
    // into them, and lays out nothing else differently: the widths only move the
    // offsets of the slots behind them, and a slot past the floor pool is a slot
    // the counting pass had no room for. So the counting pass is already the
    // shipping pass exactly when the two pools come out the same size — the
    // count and the widths are both in that one comparison, and neither has to be
    // named separately (`sizes.iter().all(|&v| v <= 16)` was the width half of
    // this written as a test on the widths rather than on the frame they lay out).
    let pool = (needed as usize).max(TEMP_POOL_MIN);
    let laid = pool_bytes(pool, &sizes);
    if laid == pool_bytes(TEMP_POOL_MIN, &[]) {
        return Ok(first);
    }
    // The second pass lays out the pool and reads the body again, and the only
    // bytes it can write differently are the pool's displacements and the frame in
    // the prologue. This pass kept every field that addresses the pool, so where
    // those are all the second pass would move, its code is already written.
    if pool == TEMP_POOL_MIN {
        let frame2 = first.frame + (laid as i64 - pool_bytes(TEMP_POOL_MIN, &[]) as i64) as i32;
        if let Some(patched) = relaid_pool(first, pool, &sizes, frame2) {
            return Ok(patched);
        }
    }
    let (fnout, again, grown) = lower_define_pass(def, layouts, declares, defines_sig, globals_set, defined_globals, shared, pool, &sizes)?;
    if again as usize > pool { return Err(format!("{} outgrew its temp pool: {again} temps for {pool} slots", def.name)); }
    // A slot is sized from what the counting pass saw it hold; a second pass that
    // asked a slot for more than it was given would be writing over its
    // neighbour, so it is an error rather than silent corruption.
    for (slot, want) in grown.iter().enumerate() {
        if *want > sizes.get(slot).copied().unwrap_or(0) {
            return Err(format!("{}: temp slot {slot} needed {want} bytes, pool laid out {} for it", def.name, sizes.get(slot).copied().unwrap_or(0)));
        }
    }
    Ok(fnout)
}

/// The largest frame this backend lays out, in bytes.
///
/// A frame is the local slots plus the temp pool, and a program asks for it at run
/// time: past the stack the process was given, the prologue's page-by-page probe
/// reaches the guard page and the process dies with a SIGSEGV. rustc accepts frames
/// past this and dies the same way on a small stack; this build refuses the function
/// by name, at lowering, so a program that cannot run is never a binary that
/// segfaults.
///
/// Five MiB of a default 8 MiB stack leaves three for the frames below — the caller
/// chain, the process's own start-up frames and libc — which is what a chain of
/// frames needs to return into. The size is also what the slot addressing can reach:
/// every slot is an `i32` `%rbp` displacement. The accumulator itself is an `i64`;
/// it used to be an `i32`, which wrapped past 2 GiB and emitted a prologue with no
/// `sub rsp` at all.
///
/// Measured, an array value is framed at 4.00x its own bytes: one 1 MiB array of
/// bytes frames 4,195,696 and is admitted with a MiB to spare, two of them frame
/// 6,293,064 and are refused with a MiB to spare. So the ceiling sits between the
/// two — a program that asked for eight MiB of stack array would die on the guard
/// page, and `rustc` runs it only because its arrays cost a quarter of ours.
pub const MAX_FRAME_BYTES: i64 = 5 * 1024 * 1024;

const TEMP_POOL_MIN: usize = 64;

/// The width a pool slot takes when it holds nothing wider than this. A slot is
/// never packed beside another, so this is also the granularity the pool is laid
/// out in: a value wider than the floor takes the whole slot it rounds up to.
const TEMP_SLOT_MIN: u64 = 16;

/// The bytes one pool slot takes for a value `bytes` wide: the floor, rounded up
/// to a whole slot.
fn slot_bytes(bytes: u64) -> u64 {
    bytes.max(TEMP_SLOT_MIN).next_multiple_of(TEMP_SLOT_MIN)
}

/// The frame a pool of `pool` slots occupies when the body materialized these
/// widths into them. This is the whole of what a second pass can lay out
/// differently, so two pools with the same bytes are two passes that agree.
fn pool_bytes(pool: usize, widths: &[u64]) -> u64 {
    (0..pool).map(|i| slot_bytes(widths.get(i).copied().unwrap_or(0))).sum()
}

fn lower_define_pass(def: &Define, layouts: &Layouts, declares: &FxHashMap<&str, &Declare>, defines_sig: &FxHashMap<&str,(&Ty,Vec<&Ty>,bool)>, globals_set: &FxHashSet<&str>, defined_globals: &FxHashSet<&str>, shared: bool, pool: usize, tmp_sizes: &[u64]) -> Result<(LoweredFn, u32, Vec<u64>), String> {
    let mut asm = Asm::new();
    // Prepass: collect slots for params, allocas and SSA dests, then the
    // reserved prologue region, then the `__ntmpN` temp pool. The pool's
    // per-slot widths come from `tmp_sizes` (empty on the counting pass,
    // where every slot takes the 16-byte floor).
    // Pre-size the slot tables for this body plus the pool, so a
    // per-function map does not rehash its way up from empty.
    let est = pool + def.params.len() + def.blocks.iter().map(|b| b.instrs.len()).sum::<usize>() + 16;
    let mut slots: FxHashMap<String,i32> = FxHashMap::with_capacity_and_hasher(est, BuildHasherDefault::default());
    let mut slot_ty: FxHashMap<String,Ty> = FxHashMap::with_capacity_and_hasher(est, BuildHasherDefault::default());
    // params slots (values)
    // Counted in `i64`: the frame is refused past `MAX_FRAME_BYTES` below, and an
    // `i32` accumulator would wrap before that check could see how far past it the
    // body went (it wrapped past 2 GiB and emitted a frame with no `sub rsp`).
    let mut frame: i64 = 0;
    let alloc_slot = |slots: &mut FxHashMap<String,i32>, slot_ty: &mut FxHashMap<String,Ty>, frame: &mut i64, name: &str, ty: &Ty| {
        if slots.contains_key(name) { return; }
        let mut seen=Vec::new(); let (sz, al) = layouts.size_align(ty, &mut seen);
        // A slot holds one value and is never packed beside another, while every
        // scalar is moved as a full register: a four-byte struct is stored and
        // loaded as eight bytes, so the slot it lives in is at least eight wide
        // and the store cannot reach into its neighbour's.
        //
        // That width is load-bearing twice over, and it hides defects as well as
        // it prevents them. It is why the native arm of `f32::to_bits` was right
        // while emitting `store i64` into an `alloca i32`: the four extra bytes
        // landed in this slot's own padding, so nothing observed the overrun. And
        // it is why an over-wide store from an overflow-flag path overran into a
        // *neighbouring* slot rather than past the frame. A slot-size floor is not
        // a store-width check: the emitter must store at the destination's own
        // type, and a check of that belongs where the store is emitted, compared
        // against the pointee's size rather than this floored one.
        let al = al.max(1);
        *frame = ((*frame + al as i64 - 1) / al as i64) * al as i64 + sz.max(8) as i64;
        // slot offset = -(*frame) gives [rbp - frame] as base of variable (size bytes)
        slots.insert(name.to_string(), -(*frame) as i32);
        slot_ty.insert(name.to_string(), ty.clone());
    };
    // params first (their incoming reg values stored in prologue)
    for (ty, name) in &def.params { if !name.is_empty() { alloc_slot(&mut slots,&mut slot_ty,&mut frame,name,ty); } }
    for b in &def.blocks { for ins in &b.instrs {
        match ins {
            Instr::Alloca{dest,ty} => alloc_slot(&mut slots,&mut slot_ty,&mut frame,dest,ty),
            _ => {}
        }
        match ins {
            Instr::Gep{dest,..} => alloc_slot(&mut slots,&mut slot_ty,&mut frame,dest,&Ty::Ptr),
            Instr::ICmp{dest,..}|Instr::FCmp{dest,..} => alloc_slot(&mut slots,&mut slot_ty,&mut frame,dest,&Ty::I1),
            _ => if let Some((d,t)) = instr_dest_ty(ins) { alloc_slot(&mut slots,&mut slot_ty,&mut frame,d,t); },
        }
    } }
    // Extract/Cmpxchg dests sized from parent types (slot_ty now populated for other dests)
    {
        let mut extra: Vec<(String,Ty)> = Vec::new();
        for b in &def.blocks { for ins in &b.instrs {
            match ins {
                Instr::Extract{dest,ty,val,idx} => {
                    let parent = match val { Operand::Var(v) => slot_ty.get(v).cloned().unwrap_or_else(|| ty.clone()), _ => ty.clone() };
                    let (_, fty) = layouts.field_offset(&parent, *idx);
                    extra.push((dest.clone(), fty));
                }
                Instr::Cmpxchg{dest,ty,..} => {
                    let pair = Ty::Struct(vec![ty.clone(), Ty::I1]);
                    extra.push((dest.clone(), pair));
                }
                _ => {}
            }
        } }
        for (n,ty) in extra { alloc_slot(&mut slots,&mut slot_ty,&mut frame,&n,&ty); }
    }
    // Temp pool: each slot is sized by what the counting pass saw it hold
    // (tmp_sizes, empty on the first pass). The second pass -- the one
    // that ships when the first does not fit -- sizes each slot by its own
    // max materialized
    // width, so a [0;10000] array through one temp costs one wide slot, not
    // a wide slot times every temp the function asks for.
    // A slot the counting pass never materialized into holds nothing on the
    // shipping pass either (temps are created deterministically), so it gets
    // the 16-byte floor below. Direct writes into a temp are recorded in
    // `note_tmp_size` callers/`tmp_sizes` via materialization (the prologue
    // snapshots no longer write into temps at all — see the reserved region
    // below); any slot a later pass asks for more than this layout gives is
    // a loud error in `lower_define`, never a silent overlap.
    // Both passes use this one sizing rule, which is what makes the
    // counting pass shippable when it fits (see `lower_define`).
    // Reserved region first: sret pointer, then one snapshot slot per GP
    // register and per xmm register, each at a fixed offset the prologue
    // reads arithmetically. No temp can alias these.
    frame += 16;
    let sret_reserved = -frame as i32;
    let mut snap_gp = [0i32; 6];
    for s in &mut snap_gp { frame += 8; *s = -frame as i32; }
    let mut snap_xmm = [0i32; 8];
    for s in &mut snap_xmm { frame += 8; *s = -frame as i32; }
    asm.pool_top = None;
    let mut tmp_slot: Vec<i32> = Vec::with_capacity(pool);
    for i in 0..pool {
        let sz = slot_bytes(tmp_sizes.get(i).copied().unwrap_or(0)) as i32;
        frame += sz as i64;
        tmp_slot.push(-frame as i32);
        // No slot_ty entry for pool slots: the only readers look up MIR
        // variable names, and a temp is never one. (The entry used to be
        // a boxed Array type per slot per pass for no reader.)
    }
    // hidden sret / incoming aggregate param slots handled via param classification in prologue (params that are agg ptrs stored)
    // Refused here, before the prologue emits a byte: an over-large frame is a
    // wall a reader can see, not a wrap and not a SIGSEGV on the guard page.
    if frame > MAX_FRAME_BYTES {
        return Err(format!(
            "{}a function frame of {frame} bytes in `{}` (more than the {MAX_FRAME_BYTES} this backend lays out on a stack)",
            crate::CODEGEN_REFUSAL,
            def.name
        ));
    }
    let frame = align_up(frame as u64, 16) as i32;
    let frame_size = frame;
    asm.pool_top = tmp_slot.first().copied();
    let is_main = def.name == "main";
    let ret_agg = is_main == false && is_agg_ty(&def.ret, layouts);
    let label_prefix = sanitize_label(&def.name);
    let mut ctx = FnCtx { asm: &mut asm, layouts, slots, slot_ty, sret_reserved, snap_gp, snap_xmm, frame_size, is_main, sret_off: None, ret_ty: def.ret.clone(), label_prefix: label_prefix.clone(), tmp_counter: 0, label_counter: 100, tmp_sizes: Vec::new(), tmp_slot, declares, defines_sig, globals_set, defined_globals, shared, phi_map: FxHashMap::default(), cur_block: String::new(), alloca_vars: def.blocks.iter().flat_map(|b| b.instrs.iter()).filter_map(|i| if let Instr::Alloca{dest,..}=i {Some(dest.as_str())} else {None}).collect() };
    // prologue
    ctx.asm.push_r(RBP);
    ctx.asm.mov_r64_r64(RBP, RSP);
    if frame_size > 0 { ctx.asm.emit_probe_sub_rsp(frame_size); }
    emit_prologue_params(&mut ctx, def, ret_agg)?;
    for block in &def.blocks {
        for ins in &block.instrs {
            if let Instr::Phi{dest,ty,incoming} = ins {
                ctx.phi_map.entry(block.label.clone()).or_default().push((dest.clone(), ty.clone(), incoming.clone()));
            }
        }
    }
    for block in &def.blocks {
        ctx.cur_block = block.label.clone();
        ctx.asm.label(&block.label);
        for ins in &block.instrs { lower_instr(&mut ctx, ins)?; }
    }
    let fsz = ctx.asm.here() as u64;
    let needed = ctx.tmp_counter;
    ctx.asm.finish_fixups()?;
    let out = LoweredFn {
        code: std::mem::take(&mut ctx.asm.code),
        relocs: ctx.asm.relocs.clone(),
        func_size: fsz,
        frame: frame_size,
        frame_imm: ctx.asm.frame_imm,
        pool_fields: std::mem::take(&mut ctx.asm.pool_fields),
        pool_top: ctx.asm.pool_top,
    };
    Ok((out, needed, std::mem::take(&mut ctx.tmp_sizes)))
}
/// `__ntmp<n>`: the lowerer's name for one temporary, built without the
/// `format!` that this name costs once per temp.
fn ntmp(n: u32) -> String {
    let mut out = String::with_capacity(14);
    out.push_str("__ntmp");
    crate::irwrite::dec(&mut out, n as u64);
    out
}

/// `<from>.phi_to_<label>`: one edge-copy block's name, built without the
/// `format!` that this name costs on every phi edge.
fn phi_to(from: &str, label: &str) -> String {
    let clean = sanitize_label(label);
    let mut out = String::with_capacity(from.len() + clean.len() + 8);
    out.push_str(from);
    out.push_str(".phi_to_");
    out.push_str(&clean);
    out
}

fn sanitize_label(s: &str) -> String {
    // One byte out per byte in, so the capacity is known: `collect` would grow
    // from empty and reallocate, and this runs on every phi edge.
    let mut out = String::with_capacity(s.len());
    out.extend(s.chars().map(|c| if c.is_ascii_alphanumeric()||c=='_'||c=='.' {c} else {'_'}));
    out
}
/// A field that occupies bytes of its own rather than a register: an array, a
/// struct, or the `i128` pair. One is copied at its own size, never as a word —
/// a word store of a four-byte array writes four bytes past the field, which is
/// the next field's first bytes. A slot is floored at eight bytes so this cannot
/// reach a neighbour slot; a field *inside* an aggregate has no such floor, and
/// rustc's repr(Rust) order interleaves members by alignment, so the field after
/// a small array is a live one: `struct S { n: u8, a: [u16; 2], k: u32 }` stores
/// `a` at offset 4 and `n` at 8.
fn copies_by_bytes(t: &Ty) -> bool {
    matches!(t, Ty::Array(..) | Ty::Struct(_) | Ty::Named(_) | Ty::I128)
}

pub fn is_agg_ty(t: &Ty, layouts: &Layouts) -> bool {
    match t { Ty::Void|Ty::Float|Ty::Double|Ty::Ptr => false, Ty::I64|Ty::I32|Ty::I16|Ty::I8|Ty::I1 => false, Ty::I128 => true, Ty::EmptyStruct => false, _ => { let mut s=Vec::new(); layouts.size_align(t,&mut s).0 > 8 } }
}
pub fn is_float_ty(t: &Ty) -> bool { matches!(t, Ty::Float|Ty::Double) }
/// The destination slot type an instruction writes, borrowed in place.
/// `None` for instructions with no ordinary dest slot: `Gep` (a pointer)
/// and `ICmp`/`FCmp` (an `i1`) carry literal types the caller supplies,
/// and `Extract`/`Cmpxchg` dests are sized from their parent types in the
/// prepass's extra loop.
fn instr_dest_ty(ins: &Instr) -> Option<(&str, &Ty)> {
    match ins {
        Instr::Alloca{dest,ty} => Some((dest, ty)),
        Instr::Load{dest,ty,..} => Some((dest, ty)),
        Instr::BinOp{dest,ty,..} => Some((dest, ty)),
        Instr::Cast{dest,to,..} => Some((dest, to)),
        Instr::Phi{dest,ty,..} => Some((dest, ty)),
        Instr::Call{dest:Some(d),ret,..} => if matches!(ret, Ty::Void) { None } else { Some((d, ret)) },
        Instr::Select{dest,ty,..} => Some((dest, ty)),
        Instr::Insert{dest,ty,..} => Some((dest, ty)),
        Instr::AtomicRmw{dest:Some(d),val_ty,..} => Some((d, val_ty)),
        _ => None,
    }
}
fn emit_prologue_params(ctx: &mut FnCtx, def: &Define, ret_agg: bool) -> Result<(),String> {
    if def.name == "main" && def.params.iter().all(|(_, name)| name.is_empty()) {
        // C main with no declared parameters: nothing to spill. A `main`
        // that declares its argc/argv (the generated capture below) takes
        // the ordinary path and its incoming registers are stored.
        return Ok(());
    }
    let mut gp = 0usize; let mut xp = 0usize;
    let mut stack_off: i32 = 16; // [rbp+16] first stack arg
    if ret_agg {
        // Hidden sret ptr (incoming in RDI) goes to its reserved slot; the
        // `__nsret` alias and `sret_off` both name that offset for the body.
        let o = ctx.sret_reserved;
        ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,o), RDI);
        ctx.slots.insert("__nsret".to_string(), o);
        ctx.sret_off = Some(o);
        gp += 1;
    }
    // Register-save: snapshot every used incoming reg into its reserved
    // slot first (agg-param copies below clobber rsi/rdi/rcx), then store
    // each param from its snapshot, or copy it in for aggregates.
    let mut classes: Vec<(bool,bool,u32)> = Vec::new(); // is_float, is_agg, gp_idx_or_xmm_idx
    for (ty, name) in &def.params {
        if name.is_empty() { continue; }
        if is_float_ty(ty) { classes.push((true,false,xp as u32)); xp+=1; }
        else if is_agg_ty(ty, &ctx.layouts) { classes.push((false,true,gp as u32)); gp+=1; }
        else { classes.push((false,false,gp as u32)); gp+=1; }
    }
    // Snapshot the incoming GP regs (rdi,rsi,rdx,rcx,r8,r9, only those
    // used) and xmm regs into their reserved slots, aliasing each as
    // `__nsnap{k}` / `__nsnapx{k}` for the assignment loop below. Copying
    // an aggregate param uses rsi/rdi/rcx, so the snapshots must land
    // before any param is stored.
    let gp_regs = [RDI,RSI,RDX,RCX,R8,R9];
    for (k,&r) in gp_regs.iter().enumerate().take(std::cmp::min(gp,6)) {
        let o = ctx.snap_gp[k];
        ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,o), r);

    }
    let xmm_regs: Vec<u32> = (0..8).collect();
    for (k,&r) in xmm_regs.iter().enumerate().take(std::cmp::min(xp,8)) {
        let o = ctx.snap_xmm[k];
        ctx.asm.movsd_mem_xmm(Mem::BaseDisp(RBP,o), r);

    }
    let mut stk = 16i32;
    let mut pi = 0usize;
    for (ty,name) in &def.params {
        if name.is_empty() { continue; }
        let (is_f,is_a,idx) = classes[pi]; pi+=1;
        let dest = ctx.slot(name);
        if is_f {
            if (idx as usize) < 8 { let so = ctx.snap_xmm[idx as usize]; ctx.asm.movsd_xmm_mem(0, Mem::BaseDisp(RBP,so)); if matches!(ty,Ty::Float) { } ctx.store_xmm0_to_slot(name, ty); }
            else { ctx.load_xmm0_from_mem(Mem::BaseDisp(RBP,stk), ty); ctx.store_xmm0_to_slot(name, ty); stk+=8; }
        } else if is_a {
            // pointer to caller copy in gp reg or stack
            let src_addr_regval: i32;
            if (idx as usize) < 6 { let so=ctx.snap_gp[idx as usize]; ctx.asm.mov_r64_mem(RSI, Mem::BaseDisp(RBP,so)); }
            else { ctx.asm.mov_r64_mem(RSI, Mem::BaseDisp(RBP,stk)); stk+=8; }
            ctx.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,dest));
            ctx.asm.mov_r64_imm32(RCX, ctx.sz(ty) as i32);
            ctx.asm.raw(&[0xF3,0xA4]); // rep movsb (rsi=src, rdi=dst) -- note RSI set above, RDI set, RCX set: order! lea RDI after mov RSI is fine (rdi!=rsi unless same... distinct)
            let _ = src_addr_regval;
        } else {
            if (idx as usize) < 6 { let so=ctx.snap_gp[idx as usize]; ctx.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,so)); }
            else { ctx.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,stk)); stk+=8; }
            // width truncate
            match ty { Ty::I1|Ty::I8 => ctx.asm.movzx_r64_r8(RAX,RAX), Ty::I16 => ctx.asm.movzx_r64_r16(RAX,RAX), Ty::I32 => {}, _=>{} }
            ctx.store_rax_to_slot(name, ty);
        }
    }
    let _ = stack_off; let _ = &mut stack_off;
    Ok(())
}
fn lower_instr(ctx: &mut FnCtx, ins: &Instr) -> Result<(),String> {
    match ins {
        Instr::Alloca{..} => Ok(()), // slot preallocated; content uninitialized like LLVM alloca
        Instr::Load{dest,ty,src,atomic} => lower_load(ctx,dest,ty,src,*atomic),
        Instr::Store{ty,val,dst,atomic} => lower_store(ctx,ty,val,dst,*atomic),
        Instr::Gep{dest,ty,base,indices} => lower_gep(ctx,dest,ty,base,indices),
        Instr::BinOp{dest,op,ty,a,b} => lower_binop(ctx,dest,op,ty,a,b),
        Instr::ICmp{dest,pred,ty,a,b} => lower_icmp(ctx,dest,pred,ty,a,b),
        Instr::FCmp{dest,pred,ty,a,b} => lower_fcmp(ctx,dest,pred,ty,a,b),
        Instr::Cast{dest,op,from,val,to} => lower_cast(ctx,dest,op,from,val,to),
        Instr::Phi{dest,ty,incoming} => lower_phi(ctx,dest,ty,incoming),
        Instr::Call{dest,ret,callee,args,variadic} => lower_call(ctx,dest.as_deref(),ret,callee,args,*variadic),
        Instr::Ret{ty,val} => lower_ret(ctx,ty,val.as_ref()),
        Instr::Br{cond,t,f} => lower_br(ctx,cond.as_ref(),t,f.as_deref()),
        Instr::Switch{ty,val,def,cases} => lower_switch(ctx,ty,val,def,cases),
        Instr::Select{dest,cond,ty,a,b} => lower_select(ctx,dest,cond,ty,a,b),
        Instr::Extract{dest,ty,val,idx} => lower_extract(ctx,dest,ty,val,*idx),
        Instr::Insert{dest,ty,val,ins:iv,ins_ty,idx} => lower_insert(ctx,dest,ty,val,iv,ins_ty,*idx),
        Instr::AtomicRmw{dest,op,ptr,val_ty,val} => lower_atomicrmw(ctx,dest.as_deref(),op,ptr,val_ty,val),
        Instr::Cmpxchg{dest,ptr,ty,cmp,new,..} => lower_cmpxchg(ctx,dest,ptr,ty,cmp,new),
        Instr::Unreachable => { ctx.asm.ud2(); Ok(()) }
    }
}
impl<'a> FnCtx<'a> {
    /// The address of a global in `reg`, by the rule the artifact type asks for:
    /// a PC-relative `lea` when this object binds the symbol, and a load from the
    /// global offset table when a shared object does not — the loader may place a
    /// symbol the artifact merely imports anywhere, so a PC-relative reference to
    /// one is a relocation `ld` refuses in a shared object.
    fn global_addr(&mut self, reg: u32, name: &str) {
        match self.shared && !self.defined_globals.contains(name) {
            true => self.asm.mov_r64_sym_got(reg, name),
            false => self.asm.lea_sym(reg, name, RelocKind::Pc32),
        }
    }
}

fn lower_load(ctx: &mut FnCtx, dest: &str, ty: &Ty, src: &Operand, _atomic: bool) -> Result<(),String> {
    let dsz = ctx.sz(ty);
    if ctx.is_agg(ty) {
        // load aggregate from ptr in RAX -> dest slot
        ctx.load_ptr_operand(src)?;
        ctx.asm.mov_r64_r64(RSI, RAX);
        let doff = ctx.slot(dest);
        ctx.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,doff));
        ctx.asm.mov_r64_imm32(RCX, dsz as i32);
        ctx.asm.raw(&[0xF3,0xA4]);
        return Ok(());
    }
    if ty.is_float() {
        ctx.load_ptr_operand(src)?;
        ctx.asm.mov_r64_r64(R11, RAX);
        ctx.load_xmm0_from_mem(Mem::Base(R11), ty);
        ctx.store_xmm0_to_slot(dest, ty);
        return Ok(());
    }
    if matches!(ty, Ty::I128) {
        ctx.load_ptr_operand(src)?;
        ctx.asm.mov_r64_r64(R11, RAX);
        ctx.asm.mov_r64_mem(RAX, Mem::Base(R11));
        ctx.asm.mov_r64_mem(RDX, Mem::BaseDisp(R11,8));
        let doff=ctx.slot(dest);
        ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff), RAX);
        ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff+8), RDX);
        return Ok(());
    }
    ctx.load_ptr_operand(src)?;
    ctx.asm.mov_r64_r64(R11, RAX);
    ctx.load_value_from_address(ty, Mem::Base(R11));
    ctx.store_rax_to_slot(dest, ty);
    Ok(())
}
fn lower_store(ctx: &mut FnCtx, ty: &Ty, val: &Operand, dst: &Operand, _atomic: bool) -> Result<(),String> {
    // dst address must be preserved across val materialization (val may be StructLit temp / call result var only - vars are slots, safe; structlit temps use temp pool slots not dst reg since dst is operand var/global addr recomputed). Order: compute dst addr into R11 first? val load uses RAX only (and memcpy uses rdi/rsi/rcx). R11 safe. But agg val copy uses rsi/rdi from slot addrs - dst in R11 preserved.
    ctx.load_ptr_operand(dst)?;
    ctx.asm.mov_r64_r64(R11, RAX);
    if ctx.is_agg(ty) || matches!(ty, Ty::I128) {
        let tmp = TempName::new(ctx.tmp_id());
        // ensure tmp slot registered size: materialize (pool slot __ntmpN exists w/ max_sz region)
        ctx.materialize_to_slot(tmp.as_str(), ty, val)?;
        let toff = ctx.slot(tmp.as_str());
        ctx.asm.mov_r64_r64(RDI, R11);
        ctx.asm.lea_r64_mem(RSI, Mem::BaseDisp(RBP,toff));
        ctx.asm.mov_r64_imm32(RCX, ctx.sz(ty) as i32);
        ctx.asm.raw(&[0xF3,0xA4]);
        return Ok(());
    }
    if ty.is_float() {
        ctx.load_val(val, ty);
        ctx.store_xmm0_to_mem(Mem::Base(R11), ty);
        return Ok(());
    }
    ctx.load_val(val, ty);
    // A store writes its destination's own width, and for a struct that is not a
    // word: a one-byte struct stored through an index sits one byte inside an
    // array, so an eight-byte store there overwrites the elements that follow it.
    // `[A { v: u8 }; 3]` read at index 2 came back as a neighbour's zero exactly
    // this way (an element store of seven bytes too many per element).
    let width = match ty {
        Ty::I1 | Ty::I8 => 1,
        Ty::I16 => 2,
        Ty::I32 => 4,
        _ => ctx.sz(ty),
    };
    match width {
        1 => ctx.asm.mov_mem_r8(Mem::Base(R11), RAX),
        2 => ctx.asm.mov_mem_r16(Mem::Base(R11), RAX),
        4 => ctx.asm.mov_mem_r32(Mem::Base(R11), RAX),
        8 => ctx.asm.mov_mem_r64(Mem::Base(R11), RAX),
        // A zero-sized value writes nothing, and 3, 5, 6 and 7 are written one
        // byte at a time so the bytes after the destination stay untouched.
        0 => {}
        n => {
            for i in 0..n {
                ctx.asm.mov_mem_r8(Mem::BaseDisp(R11, i as i32), RAX);
                if i + 1 < n {
                    ctx.asm.shr_r64_imm(RAX, 8);
                }
            }
        }
    }
    Ok(())
}
fn lower_gep(ctx: &mut FnCtx, dest: &str, ty: &Ty, base: &Operand, indices: &[(Ty,Operand)]) -> Result<(),String> {
    lower_gep_impl(ctx, dest, ty, base, indices)
}
fn lower_gep_impl(ctx: &mut FnCtx, dest: &str, ty: &Ty, base: &Operand, indices: &[(Ty,Operand)]) -> Result<(),String> {
    // accumulator in R11
    ctx.load_ptr_operand(base)?;
    ctx.asm.mov_r64_r64(R11, RAX);
    let mut cur = ty.clone();
    for (pos,(ity,iop)) in indices.iter().enumerate() {
        if pos==0 {
            let esz = ctx.sz(ty);
            // rax = idx (load_val) ; if idx const small, use lea scaled? use imul: mov idx->rax, imul rax, esz, add r11, rax
            ctx.load_val(iop, ity);
            if esz != 1 { ctx.asm.mov_r64_imm32(RDX, esz as i32); ctx.asm.imul_r64_r64(RAX, RDX); }
            ctx.asm.add_r64_r64(R11, RAX);
            continue;
        }
        match &cur {
            Ty::Struct(_) | Ty::Named(_) => {
                let (fo, ft) = ctx.layouts.field_offset(&cur, match iop { Operand::Int(v) => *v as u32, _ => 0 });
                if fo!=0 { ctx.asm.add_r64_imm32(R11, fo as i32); }
                cur = ft;
            }
            Ty::Array(_, e) => {
                let esz = ctx.sz(e);
                ctx.load_val(iop, ity);
                if esz != 1 { let save=RAX; ctx.asm.mov_r64_r64(RDX, save); ctx.asm.mov_r64_imm32(RAX, esz as i32); ctx.asm.imul_r64_r64(RDX, RAX); ctx.asm.mov_r64_r64(RAX, RDX); }
                ctx.asm.add_r64_r64(R11, RAX);
                cur = (**e).clone();
            }
            Ty::I8|Ty::I1|Ty::I16|Ty::I32|Ty::I64|Ty::Ptr|Ty::Float|Ty::Double => {
                // scalar gep (only pos1 on scalar is invalid; treat as byte)
                ctx.load_val(iop, ity);
                ctx.asm.add_r64_r64(R11, RAX);
            }
            _ => {
                ctx.load_val(iop, ity);
                ctx.asm.add_r64_r64(R11, RAX);
            }
        }
    }
    ctx.asm.mov_r64_r64(RAX, R11);
    ctx.store_rax_to_slot(dest, &Ty::Ptr);
    Ok(())
}
fn lower_binop(ctx: &mut FnCtx, dest: &str, op: &str, ty: &Ty, a: &Operand, b: &Operand) -> Result<(),String> {
    if ty.is_float() { return lower_fbinop(ctx,dest,op,ty,a,b); }
    if matches!(ty, Ty::I128) { return lower_binop128(ctx,dest,op,ty,a,b); }
    // rax = a, rdx = b (preserve: load a->r11? use rcx for b)
    // load b into RCX first (load_val uses rax), then a into RAX, op rax, rcx
    ctx.load_val(b, ty); if matches!(op,"sdiv"|"srem") { sign_extend_int(ctx, ty, RAX); } ctx.mov_to_reg(RCX, RAX);
    ctx.load_val(a, ty); if matches!(op,"sdiv"|"srem"|"ashr") { sign_extend_int(ctx, ty, RAX); }
    match op {
        "add" => ctx.asm.add_r64_r64(RAX, RCX),
        "sub" => ctx.asm.sub_r64_r64(RAX, RCX),
        "mul" => ctx.asm.imul_r64_r64(RAX, RCX),
        "and" => ctx.asm.alu_rr(0x21,true,RAX,RCX),
        "or" => ctx.asm.alu_rr(0x09,true,RAX,RCX),
        "xor" => ctx.asm.alu_rr(0x31,true,RAX,RCX),
        "shl" => { ctx.asm.mov_r64_r64(RCX, RCX); ctx.asm.shl_cl(RAX); }
        "lshr" => ctx.asm.shr_cl(RAX),
        "ashr" => ctx.asm.sar_cl(RAX),
        "udiv"|"sdiv"|"urem"|"srem" => {
            // b in rcx; a in rax. Guard div-by-zero -> __udiv trap? Rust panics handled earlier by checks in IR (div instructions only after check blocks in generated code?). x86 div by zero raises SIGFPE (exit differs). Emit guard: test rcx,rcx; jne ok; ud2
            let ok = ctx.fresh_label();
            ctx.asm.test_r64_r64(RCX, RCX);
            ctx.asm.jcc_label(cc_ne(), &ok);
            ctx.asm.ud2();
            ctx.asm.label(&ok);
            let is_signed = op.starts_with('s');
            if is_signed {
                // idiv: cqo; idiv rcx ; rem in rdx
                ctx.asm.cqo();
                ctx.asm.idiv_r64(RCX);
                if op=="srem" { ctx.mov_to_reg(RAX, RDX); }
            } else {
                ctx.asm.xor_r64_r64(RDX, RDX);
                ctx.asm.div_r64(RCX);
                if op=="urem" { ctx.mov_to_reg(RAX, RDX); }
            }
        }
        "fneg" => unreachable!(),
        _ => return Err(format!("binop {op}")),
    }
    if matches!(op,"sdiv"|"srem") && is_narrow_int(ty) { sign_extend_int(ctx, ty, RAX); } else { mask_int(ctx, ty, RAX); }
    ctx.store_rax_to_slot(dest, ty);
    Ok(())
}
pub fn mask_int(ctx: &mut FnCtx, ty: &Ty, reg: u32) {
    match ty { Ty::I1 => ctx.asm.and_r64_imm32(reg,1), Ty::I8 => { if reg==RAX {ctx.asm.movzx_r64_r8(RAX,RAX);} else {ctx.asm.mov_r64_r64(R11,reg); ctx.asm.movzx_r64_r8(R11,R11); ctx.mov_to_reg(reg,R11);} }, Ty::I16 => ctx.asm.movzx_r64_r16(reg,reg), Ty::I32 => { if reg==RAX { /* 32-bit ops zero high; for 64-bit ops results may exceed: mask */ ctx.asm.and_r64_imm32(reg, -1); } }, _=>{} }
}
fn lower_fbinop(ctx: &mut FnCtx, dest: &str, op: &str, ty: &Ty, a: &Operand, b: &Operand) -> Result<(),String> {
    if op=="fneg" {
        ctx.load_val(a, ty); // xmm0
        // xor sign bit: movq rax,xmm0; xor rax, sign; movq xmm0,rax
        if matches!(ty,Ty::Double) {
            ctx.asm.movq_r64_xmm(RAX,0);
            ctx.asm.mock_xor_sign64();
            ctx.asm.movq_xmm_r64b(0,RAX);
        } else {
            ctx.asm.raw(&[0x66,0x0F,0x7E,0xC0]); /* movd eax,xmm0 */
            ctx.asm.mov_r32_imm32(RCX, i32::MIN);
            ctx.asm.xor_r64_r64(RAX, RCX);
            ctx.asm.raw(&[0x66,0x0F,0x6E,0xC0]); /* movd xmm0,eax */
        }
        ctx.store_xmm0_to_slot(dest, ty);
        return Ok(());
    }
    // xmm1 = b
    match b { Operand::Var(v) => { let o=ctx.slot(v); if matches!(ty,Ty::Float){ctx.asm.movss_xmm_mem(1,Mem::BaseDisp(RBP,o));} else {ctx.asm.movsd_xmm_mem(1,Mem::BaseDisp(RBP,o));} }, Operand::Float(f) => { if matches!(ty,Ty::Float){ ctx.asm.mov_r32_imm32(RAX, (*f as f32).to_bits() as i32); ctx.asm.raw(&[0x66,0x0F,0x6E,0xC8]); /* movd xmm1,eax */ } else { ctx.load_imm64(f.to_bits()); ctx.asm.movq_xmm_r64b(1,RAX); } }, _ => { ctx.load_val(b,ty); ctx.asm.raw(&[0x66,0x0F,0x28,0xC8]); /* movapd xmm1,xmm0 */ } }
    ctx.load_val(a, ty); // xmm0
    match op {
        "fadd" => if matches!(ty,Ty::Float){ctx.asm.addss(0,1);}else{ctx.asm.addsd(0,1);},
        "fsub" => if matches!(ty,Ty::Float){ctx.asm.subss(0,1);}else{ctx.asm.subsd(0,1);},
        "fmul" => if matches!(ty,Ty::Float){ctx.asm.mulss(0,1);}else{ctx.asm.mulsd(0,1);},
        "fdiv" => if matches!(ty,Ty::Float){ctx.asm.divss(0,1);}else{ctx.asm.divsd(0,1);},
        "frem" => {
            // xmm0=a (already), xmm1=b; call fmod/fmodf: args xmm0,xmm1 (already), al=0
            let fname = if matches!(ty,Ty::Float) {"fmodf"} else {"fmod"};
            ctx.asm.mov_r64_imm32(RAX,0);
            ctx.asm.call_sym(fname);
            // result xmm0
        }
        _ => return Err(format!("fbinop {op}")),
    }
    ctx.store_xmm0_to_slot(dest, ty);
    Ok(())
}
fn lower_icmp(ctx: &mut FnCtx, dest: &str, pred: &str, ty: &Ty, a: &Operand, b: &Operand) -> Result<(),String> {
    if matches!(ty, Ty::I128) { return lower_icmp128(ctx,dest,pred,a,b); }
    // `load_val` widens i1/i8/i16 with `movzx`, and `mov r32` zeroes the high half,
    // so a narrow operand arrives zero-extended. The compare is made on the full
    // 64-bit registers, so a signed predicate over a narrow operand has to read the
    // operand's own sign first: without this `icmp slt i32 %x, 0` on `-1` compares
    // `4294967295` against zero and answers false.
    let signed_narrow = is_signed_pred(pred) && is_narrow_int(ty);
    ctx.load_val(b, ty);
    if signed_narrow { sign_extend_int(ctx, ty, RAX); }
    ctx.mov_to_reg(RCX, RAX);
    ctx.load_val(a, ty);
    if signed_narrow { sign_extend_int(ctx, ty, RAX); }
    ctx.asm.cmp_r64_r64(RAX, RCX);
    let cc = icmp_cc(pred);
    ctx.asm.mov_r64_imm32(RAX,0);
    ctx.asm.setcc_r8(cc, RAX);
    ctx.store_rax_to_slot(dest, &Ty::I1);
    Ok(())
}
fn is_narrow_int(ty: &Ty) -> bool { matches!(ty, Ty::I1|Ty::I8|Ty::I16|Ty::I32) }

/// An integer immediate as the register holds it after a load of its own type: a
/// narrow load zero-extends, so the immediate is masked to that width rather than
/// sign-extended into the full register.
fn narrow_immediate(ty: &Ty, value: i128) -> u64 {
    match ty {
        Ty::I1 | Ty::I8 => value as u8 as u64,
        Ty::I16 => value as u16 as u64,
        Ty::I32 => value as u32 as u64,
        _ => value as i64 as u64,
    }
}
/// Widening a narrow integer to the width the compare is made at, taking its sign.
fn sign_extend_int(ctx: &mut FnCtx, ty: &Ty, reg: u32) {
    match ty {
        Ty::I1 => ctx.asm.and_r64_imm32(reg,1),
        Ty::I8 => ctx.asm.movsx_r64_r8(reg, reg),
        Ty::I16 => ctx.asm.movsx_r64_r16(reg, reg),
        Ty::I32 => ctx.asm.movsx_r64_r32(reg, reg),
        _ => {}
    }
}
fn icmp_cc(pred: &str) -> u8 {
    match pred { "eq"=>cc_e(), "ne"=>cc_ne(), "ugt"=>cc_a(), "uge"=>cc_ae(), "ult"=>cc_b(), "ule"=>cc_be(), "sgt"=>cc_g(), "sge"=>cc_ge(), "slt"=>cc_l(), "sle"=>cc_le(), _=>cc_e() }
}
fn is_signed_pred(pred: &str) -> bool { matches!(pred,"sgt"|"sge"|"slt"|"sle") }
fn lower_fcmp(ctx: &mut FnCtx, dest: &str, pred: &str, ty: &Ty, a: &Operand, b: &Operand) -> Result<(),String> {
    match b { Operand::Var(v) => { let o=ctx.slot(v); if matches!(ty,Ty::Float){ctx.asm.movss_xmm_mem(1,Mem::BaseDisp(RBP,o));} else {ctx.asm.movsd_xmm_mem(1,Mem::BaseDisp(RBP,o));} }, Operand::Float(f) => { if matches!(ty,Ty::Float){ ctx.asm.mov_r32_imm32(RAX, (*f as f32).to_bits() as i32); ctx.asm.raw(&[0x66,0x0F,0x6E,0xC8]); } else { ctx.load_imm64(f.to_bits()); ctx.asm.movq_xmm_r64b(1,RAX); } }, _ => { ctx.load_val(b,ty); ctx.asm.raw(&[0x66,0x0F,0x28,0xC8]); } }
    ctx.load_val(a, ty);
    if matches!(ty,Ty::Float){ ctx.asm.ucomiss(0,1); } else { ctx.asm.ucomisd(0,1); }
    // unordered (PF=1,CF=1,ZF=1) for NaN. Ordered preds false on NaN; oeq false, one false, ogt/oge/olt/ole false; une true (pred is une), uno true.
    let (cc, true_on_unordered) = fcmp_cc(pred);
    ctx.asm.mov_r64_imm32(RAX,0);
    if true_on_unordered {
        // result = 1 if unordered OR cc holds. unordered check: jp (PF) -> set 1
        let lset=ctx.fresh_label(); let ldone=ctx.fresh_label();
        ctx.asm.jcc_label(cc_p(), &lset);
        ctx.asm.setcc_r8(cc, RAX);
        ctx.asm.jmp_label(&ldone);
        ctx.asm.label(&lset);
        ctx.asm.mov_r64_imm32(RAX,1);
        ctx.asm.label(&ldone);
    } else {
        // ordered: must be false if unordered. jp -> skip set (rax stays 0... but setcc writes al only; ensure rax==0 before: mov eax,0 above; setcc sets al=cc)
        // ucomisd NaN sets ZF=1 so eq-cc would set 1 wrongly. Guard:
        let ldone=ctx.fresh_label();
        ctx.asm.jcc_label(cc_p(), &ldone);
        ctx.asm.setcc_r8(cc, RAX);
        ctx.asm.label(&ldone);
    }
    ctx.store_rax_to_slot(dest, &Ty::I1);
    Ok(())
}
fn fcmp_cc(pred: &str) -> (u8,bool) {
    // returns (cc for ordered case, true if NaN => true)
    match pred {
        "oeq"|"ueq" => (cc_e(), pred=="ueq"),
        "one"|"une" => (cc_ne(), pred=="une"),
        "ogt"|"ugt" => (cc_a(), pred.starts_with('u')),
        "oge"|"uge" => (cc_ae(), pred.starts_with('u')),
        "olt"|"ult" => (cc_b(), pred.starts_with('u')),
        "ole"|"ule" => (cc_be(), pred.starts_with('u')),
        "ord" => (cc_np(), false),
        "uno" => (cc_p(), true),
        _ => (cc_e(), false),
    }
}

fn lower_cast(ctx: &mut FnCtx, dest: &str, op: &str, from: &Ty, val: &Operand, to: &Ty) -> Result<(),String> {
    match op {
        "trunc" => {
            // the low word of a 128-bit value is its low eight bytes
            ctx.load_val(val, if matches!(from, Ty::I128) { &Ty::I64 } else { from });
            mask_int(ctx, to, RAX);
            ctx.store_rax_to_slot(dest, to); Ok(())
        }
        "zext" => {
            // rax already zero-extended by load (i1 &1? load i1 via mov_r8+movzx yes; i8/i16 movzx; i32 zero-ext)
            ctx.load_val(val, from);
            if matches!(to, Ty::I128) && !matches!(from, Ty::I128) {
                // widening into sixteen bytes: the high half is the type's own zero
                ctx.asm.xor_r64_r64(RDX, RDX);
                store128_pair(ctx, dest);
                return Ok(());
            }
            ctx.store_rax_to_slot(dest, to); Ok(())
        }
        "sext" => {
            ctx.load_val(val, from);
            match from {
                Ty::I1 => ctx.asm.and_r64_imm32(RAX,1),
                Ty::I8 => ctx.asm.movsx_r64_r8(RAX,RAX),
                Ty::I16 => ctx.asm.movsx_r64_r16(RAX,RAX),
                Ty::I32 => ctx.asm.movsx_r64_r32(RAX,RAX),
                _ => {}
            }
            if matches!(to, Ty::I128) && !matches!(from, Ty::I128) {
                // widening into sixteen bytes: the high half is the sign
                ctx.mov_to_reg(RDX, RAX);
                ctx.asm.mov_r64_imm32(RCX, 63);
                ctx.asm.sar_cl(RDX);
                store128_pair(ctx, dest);
                return Ok(());
            }
            ctx.store_rax_to_slot(dest, to); Ok(())
        }
        "ptrtoint" => { ctx.load_ptr_operand(val).map(|_|{ ctx.store_rax_to_slot(dest,to); })?; Ok(()) }
        "inttoptr" => { ctx.load_val(val, from); ctx.store_rax_to_slot(dest, &Ty::Ptr); Ok(()) }
        "bitcast" => {
            if from.is_float() && !to.is_float() { ctx.load_val(val, from); ctx.asm.movq_r64_xmm(RAX,0); ctx.store_rax_to_slot(dest,to); }
            else if !from.is_float() && to.is_float() { ctx.load_val(val, from); if matches!(to,Ty::Double){ctx.asm.movq_xmm_r64b(0,RAX);} else {ctx.asm.raw(&[0x66,0x0F,0x6E,0xC0]);} ctx.store_xmm0_to_slot(dest,to); }
            else { ctx.load_val(val, from); ctx.store_xmm0_to_slot(dest,to); }
            Ok(())
        }
        "fptrunc" => { ctx.load_val(val, from); /* xmm0 double -> cvtsd2ss */ ctx.asm.raw(&[0xF2,0x0F,0x5A,0xC0]); ctx.store_xmm0_to_slot(dest,to); Ok(()) }
        "fpext" => { ctx.load_val(val, from); ctx.asm.raw(&[0xF3,0x0F,0x5A,0xC0]); ctx.store_xmm0_to_slot(dest,to); Ok(()) }
        "sitofp" => lower_sitofp(ctx,dest,from,val,to),
        "uitofp" => lower_uitofp(ctx,dest,from,val,to),
        "fptosi" => lower_fptosi(ctx,dest,from,val,to),
        "fptoui" => lower_fptoui(ctx,dest,from,val,to),
        _ => Err(format!("cast {op}")),
    }
}
fn load128_pair(ctx: &mut FnCtx, val: &Operand) {
    match val {
        Operand::Var(v) => { let o=ctx.slot(v); ctx.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,o)); ctx.asm.mov_r64_mem(RDX, Mem::BaseDisp(RBP,o+8)); }
        // A 128-bit constant is sixteen bytes wide, so its halves are read off the
        // constant rather than guessed from the low word's sign.
        Operand::Int(x) => { ctx.asm.mov_r64_imm64(RAX, *x as u64); ctx.asm.mov_r64_imm64(RDX, (*x >> 64) as u64); }
        Operand::UInt(x) => { ctx.asm.mov_r64_imm64(RAX, *x as u64); ctx.asm.mov_r64_imm64(RDX, (*x >> 64) as u64); }
        _ => { ctx.load_val(val,&Ty::I64); ctx.asm.xor_r64_r64(RDX,RDX); }
    }
}
fn store128_pair(ctx: &mut FnCtx, dest: &str) {
    let o=ctx.slot(dest);
    ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,o), RAX);
    ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,o+8), RDX);
}
fn call_libgcc128(ctx: &mut FnCtx, name: &str, a: &Operand, b: &Operand) -> Result<(),String> {
    // __divti3 etc ABI: rdi=lo1,rsi=hi1,rdx=lo2,rcx=hi2 -> rax=lo,rdx=hi (SysV i128 in regs).
    // Both operands are read before either is written: loading the second one into
    // rax/rdx would otherwise overwrite the first one's halves still sitting there.
    load128_pair(ctx, a); ctx.mov_to_reg(R8,RAX); ctx.mov_to_reg(R9,RDX);
    load128_pair(ctx, b); ctx.mov_to_reg(R10,RAX); ctx.mov_to_reg(R11,RDX);
    ctx.mov_to_reg(RDI,R8); ctx.mov_to_reg(RSI,R9); ctx.mov_to_reg(RDX,R10); ctx.mov_to_reg(RCX,R11);
    ctx.asm.call_sym(name);
    Ok(())
}
fn lower_sitofp(ctx: &mut FnCtx, dest: &str, from: &Ty, val: &Operand, to: &Ty) -> Result<(),String> {
    if matches!(from, Ty::I128) {
        load128_pair(ctx, val);
        ctx.mov_to_reg(RSI,RDX); ctx.mov_to_reg(RDI,RAX);
        let fname = if matches!(to,Ty::Float) {"__floattisf"} else {"__floattidf"};
        ctx.asm.call_sym(fname);
        ctx.store_xmm0_to_slot(dest,to); return Ok(());
    }
    if matches!(to,Ty::Float) {
        ctx.load_val(val, &Ty::I64);
        // sign-extend narrow first
        match from { Ty::I8=>ctx.asm.movsx_r64_r8(RAX,RAX), Ty::I16=>ctx.asm.movsx_r64_r16(RAX,RAX), Ty::I32=>ctx.asm.movsx_r64_r32(RAX,RAX), Ty::I1=>ctx.asm.and_r64_imm32(RAX,1), _=>{} }
        ctx.asm.cvtsi2ss(0,RAX);
    } else {
        ctx.load_val(val, &Ty::I64);
        match from { Ty::I8=>ctx.asm.movsx_r64_r8(RAX,RAX), Ty::I16=>ctx.asm.movsx_r64_r16(RAX,RAX), Ty::I32=>ctx.asm.movsx_r64_r32(RAX,RAX), Ty::I1=>ctx.asm.and_r64_imm32(RAX,1), _=>{} }
        ctx.asm.cvtsi2sd(0,RAX);
    }
    ctx.store_xmm0_to_slot(dest,to); Ok(())
}
fn lower_uitofp(ctx: &mut FnCtx, dest: &str, from: &Ty, val: &Operand, to: &Ty) -> Result<(),String> {
    if matches!(from, Ty::I128) {
        load128_pair(ctx, val);
        ctx.mov_to_reg(RSI,RDX); ctx.mov_to_reg(RDI,RAX);
        let fname = if matches!(to,Ty::Float) {"__floatuntisf"} else {"__floatuntidf"};
        ctx.asm.call_sym(fname);
        ctx.store_xmm0_to_slot(dest,to); return Ok(());
    }
    // A 64-bit source has no signed conversion that covers it: `cvtsi2sd` reads
    // the top bit, so every value at or above 2^63 comes out negative. The wide
    // path halves it, doubles the conversion and adds the bit it dropped — and it
    // is a branch, so it owns the labels. Emitting half of it here first is what
    // left `u64 as f64` a `BUSTY001` this encoder reported as `undefined label
    // main.L101`: the branch was emitted into a label nothing ever defined.
    if from.bits() >= 64 {
        return lower_uitofp_large(ctx, dest, from, val, to);
    }
    ctx.load_val(val, &Ty::I64); // zero-extended
    if matches!(to,Ty::Float) { ctx.asm.cvtsi2ss(0,RAX); } else { ctx.asm.cvtsi2sd(0,RAX); }
    ctx.store_xmm0_to_slot(dest,to); Ok(())
}
impl FnCtx<'_> {
    pub fn load_f64_imm_to_xmm(&mut self, xmm: u32, f: f64) {
        self.load_imm64(f.to_bits());
        match xmm { 0 => self.asm.movq_xmm_r64b(0,RAX), 1 => self.asm.movq_xmm_r64b(1,RAX), _ => self.asm.movq_xmm_r64b(xmm,RAX) }
    }
    pub fn load_f32_imm_to_xmm(&mut self, xmm: u32, f: f32) {
        self.asm.mov_r32_imm32(RAX, f.to_bits() as i32);
        // movd xmm, eax
        match xmm { 0=>{self.asm.raw(&[0x66,0x0F,0x6E,0xC0]);}, 1=>{self.asm.raw(&[0x66,0x0F,0x6E,0xC8]);}, _=>{self.asm.raw(&[0x66,0x0F,0x6E,0xC0]);} }
    }
}
fn lower_uitofp_large(ctx: &mut FnCtx, dest: &str, _from: &Ty, val: &Operand, to: &Ty) -> Result<(),String> {
    // redo cleanly (caller already clobbered; reload val)
    ctx.load_val(val, &Ty::I64);
    let lsmall=ctx.fresh_label(); let ldone=ctx.fresh_label();
    ctx.asm.test_r64_r64(RAX,RAX);
    ctx.asm.jcc_label(cc_ns(), &lsmall);
    ctx.asm.mov_r64_r64(RCX, RAX); // orig
    ctx.asm.mov_r64_r64(R11, RAX);
    ctx.asm.shr_r64_imm(R11,1);
    ctx.asm.cvtsi2sd(0,R11);
    ctx.load_f64_imm_to_xmm(1, 2.0);
    // Doubling in *double* the value just converted, whatever the target is: an
    // `f32` target narrows once at the end (`cvtsd2ss`) rather than doing its
    // arithmetic on the double's bytes, which is what made `(1u64 << 63) as f32`
    // print half the value.
    ctx.asm.mulsd(0,1);
    ctx.asm.and_r64_imm32(RCX,1);
    ctx.asm.cvtsi2sd(1,RCX);
    ctx.asm.addsd(0,1);
    ctx.asm.jmp_label(&ldone);
    ctx.asm.label(&lsmall);
    ctx.load_val(val, &Ty::I64);
    ctx.asm.cvtsi2sd(0,RAX);
    ctx.asm.label(&ldone);
    // The wide path is arithmetic in a double — halving, `cvtsi2sd`, doubling —
    // because that is the only conversion the hardware gives one instruction. An
    // `f32` target takes the narrowing here: storing the double's bytes into a
    // float slot would have kept its exponent and printed a value no cast names.
    if matches!(to, Ty::Float) { ctx.asm.cvtsd2ss(0, 0); }
    ctx.store_xmm0_to_slot(dest,to); Ok(())
}
fn lower_fptosi(ctx: &mut FnCtx, dest: &str, from: &Ty, val: &Operand, to: &Ty) -> Result<(),String> {
    if matches!(to, Ty::I128) {
        ctx.load_val(val, from);
        let fname = if matches!(from,Ty::Float) {"__fixsfti"} else {"__fixdfti"};
        // float arg in xmm0 already; int128 result rax:rdx
        ctx.asm.call_sym(fname);
        store128_pair(ctx,dest); return Ok(());
    }
    ctx.load_val(val, from);
    if matches!(from,Ty::Float) { ctx.asm.cvttss2si(RAX,0); } else { ctx.asm.cvttsd2si(RAX,0); }
    mask_int(ctx,to,RAX);
    // Only a value inside the target's range reaches here: the guards that
    // saturate it and the NaN that becomes zero are in the IR
    // (`cast_value`'s float-to-int arm), which is the one description both
    // encoders read. `cvtt..si` truncates toward zero, which is what rustc's
    // `as` does inside the range, and the mask is then a no-op.
    ctx.store_rax_to_slot(dest,to); Ok(())
}
fn lower_fptoui(ctx: &mut FnCtx, dest: &str, from: &Ty, val: &Operand, to: &Ty) -> Result<(),String> {
    if matches!(to, Ty::I128) {
        ctx.load_val(val, from);
        let fname = if matches!(from,Ty::Float) {"__fixunsfti"} else {"__fixunsdfti"};
        ctx.asm.call_sym(fname);
        store128_pair(ctx,dest); return Ok(());
    }
    // unsigned: if x < 2^63 cvttsd2si works; else subtract 2^63, cvtt, set top bit. Negative -> 0 (saturate): Rust `as` saturates; LLVM fptoui is poison on neg/OOB. llc: cvtt + fixup gives saturation-ish. Implement: 
    ctx.load_val(val, from); // xmm0
    let w = to.bits();
    if w >= 64 {
        // compare with 0: ucomisd xmm0, zero
        ctx.load_f64_imm_to_xmm(1, 0.0);
        if matches!(from,Ty::Float){ctx.asm.ucomiss(0,1);}else{ctx.asm.ucomisd(0,1);}
        let lneg=ctx.fresh_label(); let lsmall=ctx.fresh_label(); let ldone=ctx.fresh_label();
        ctx.asm.jcc_label(cc_b(), &lneg); // CF=1: x<0 or unordered -> 0 (NaN->0 saturate)
        ctx.load_f64_imm_to_xmm(1, 9223372036854775808.0); // 2^63
        if matches!(from,Ty::Float){ctx.asm.ucomiss(0,1);}else{ctx.asm.ucomisd(0,1);}
        ctx.asm.jcc_label(cc_b(), &lsmall); // x < 2^63
        // big: xmm0 -= 2^63; cvtt -> rax; rax |= 1<<63
        // xmm1 still = 2^63 const (reload val first! load_val clobbered? val in xmm0 preserved through const load to xmm1 yes)
        if matches!(from,Ty::Float){ctx.asm.subss(0,1);}else{ctx.asm.subsd(0,1);}
        if matches!(from,Ty::Float){ctx.asm.cvttss2si(RAX,0);}else{ctx.asm.cvttsd2si(RAX,0);}
        ctx.asm.mov_r64_imm64(R11, 0x8000000000000000);
        ctx.asm.alu_rr(0x09,true,RAX,R11); // or rax, r11 (op_rm form: or r/m64, r64 = 09 /r with reg=r11, rm=rax)
        ctx.asm.jmp_label(&ldone);
        ctx.asm.label(&lsmall);
        ctx.load_val(val, from);
        if matches!(from,Ty::Float){ctx.asm.cvttss2si(RAX,0);}else{ctx.asm.cvttsd2si(RAX,0);}
        ctx.asm.jmp_label(&ldone);
        ctx.asm.label(&lneg);
        ctx.asm.xor_eax_eax();
        ctx.asm.label(&ldone);
        ctx.store_rax_to_slot(dest,to); return Ok(());
    }
    // A narrow unsigned target: the value is in `0..2^w` by the IR's guards, so
    // the 64-bit conversion is exact for it and the mask only clears the register
    // above the type's width.
    ctx.load_val(val, from);
    if matches!(from,Ty::Float){ctx.asm.cvttss2si(RAX,0);}else{ctx.asm.cvttsd2si(RAX,0);}
    mask_int(ctx,to,RAX);
    ctx.store_rax_to_slot(dest,to); Ok(())
}
fn lower_phi(ctx: &mut FnCtx, dest: &str, ty: &Ty, incoming: &[(Operand,String)]) -> Result<(),String> {
    let _ = (ctx, dest, ty, incoming);
    Ok(())
}
fn emit_edge_copies(ctx: &mut FnCtx, from_block: &str, to_block: &str) -> Result<(),String> {
    if let Some(phis) = ctx.phi_map.get(to_block).cloned() {
        for (dest, ty, incoming) in &phis {
            for (op, pred) in incoming {
                if pred == from_block {
                    ctx.materialize_to_slot(dest, ty, op)?;
                }
            }
        }
    }
    Ok(())
}
fn lower_br(ctx: &mut FnCtx, cond: Option<&Operand>, t: &str, f: Option<&str>) -> Result<(),String> {
    let from = ctx.cur_block.clone();
    match (cond, f) {
        (None, None) => { emit_edge_copies(ctx, &from, t)?; ctx.asm.jmp_label(t); }
        (Some(c), Some(fl)) => {
            ctx.load_val(c, &Ty::I1);
            ctx.asm.cmp_r64_imm32(RAX,0);
            let tt = phi_to(&from, t);
            let ft = phi_to(&from, fl);
            ctx.asm.jcc_label(cc_ne(), &tt);
            ctx.asm.jmp_label(&ft);
            ctx.asm.label(&tt);
            emit_edge_copies(ctx, &from, t)?;
            ctx.asm.jmp_label(t);
            ctx.asm.label(&ft);
            emit_edge_copies(ctx, &from, fl)?;
            ctx.asm.jmp_label(fl);
        }
        _ => return Err("br shape".into()),
    }
    Ok(())
}
fn lower_switch(ctx: &mut FnCtx, ty: &Ty, val: &Operand, def: &str, cases: &[(i128,String)]) -> Result<(),String> {
    let from = ctx.cur_block.clone();
    // The value is read at its own width, and each key is masked to that width
    // before the compare. A slot holds one word whatever the type, so an
    // eight-byte read of an `i32` tag carries the payload's first bytes with it
    // and no case matches: `enum Pair { M(B), N(B) }` holding `N(B(4))` read
    // `4294967297` and fell to the default, which is how a dropped enum's drop
    // glue reached no arm at all. Keys are compared as the bits the IR means,
    // so a negative key at a narrow width is its two's complement there, and a
    // key wider than 32 bits is not truncated.
    let bits = match ty.bits() { 0 => 64, bits => bits };
    let mask: u64 = if bits >= 64 { u64::MAX } else { (1u64 << bits) - 1 };
    ctx.load_val(val, ty);
    ctx.asm.mov_r64_r64(R11, RAX);
    let mut targets: Vec<String> = Vec::new();
    for (v,lab) in cases {
        ctx.asm.mov_r64_r64(RAX, R11);
        ctx.asm.mov_r64_imm64(RCX, (*v as u64) & mask);
        ctx.asm.cmp_r64_r64(RAX, RCX);
        let tl = phi_to(&from, lab);
        ctx.asm.jcc_label(cc_e(), &tl);
        targets.push(lab.clone());
    }
    let dtl = phi_to(&from, def);
    ctx.asm.jmp_label(&dtl);
    for lab in &targets {
        let tl = phi_to(&from, lab);
        ctx.asm.label(&tl);
        emit_edge_copies(ctx, &from, lab)?;
        ctx.asm.jmp_label(lab);
    }
    ctx.asm.label(&dtl);
    emit_edge_copies(ctx, &from, def)?;
    ctx.asm.jmp_label(def);
    let _ = ty;
    Ok(())
}
fn lower_select(ctx: &mut FnCtx, dest: &str, cond: &Operand, ty: &Ty, a: &Operand, b: &Operand) -> Result<(),String> {
    let lt = ctx.fresh_label(); let ld = ctx.fresh_label();
    ctx.load_val(cond, &Ty::I1);
    ctx.asm.cmp_r64_imm32(RAX,0);
    ctx.asm.jcc_label(cc_ne(), &lt);
    // b branch
    ctx.materialize_to_slot(dest, ty, b)?;
    ctx.asm.jmp_label(&ld);
    ctx.asm.label(&lt);
    ctx.materialize_to_slot(dest, ty, a)?;
    ctx.asm.label(&ld);
    Ok(())
}
fn lower_extract(ctx: &mut FnCtx, dest: &str, ty: &Ty, val: &Operand, idx: u32) -> Result<(),String> {
    // A field read needs an address: when the aggregate is a literal or a
    // constant expression rather than a variable, lay it out in a temp first.
    if !matches!(val, Operand::Var(_) | Operand::Global(_)) {
        let id = ctx.tmp_id();
        let tmp = ctx.tmp_name(id);
        ctx.materialize_to_slot(&tmp, ty, val)?;
        return lower_extract(ctx, dest, ty, &Operand::Var(tmp), idx);
    }
    // dest slot allocated fallback size? instr_dest_ty gave no slot for Extract (field type unknown at prepass without val type). Fix prepass: Extract dest ty = field ty. parse stored parent ty only. Compute field from val operand slot type:
    // The instruction names the aggregate it reads, so that type is the layout to
    // walk; a variable's own recorded type is only the fallback for the dialects
    // that spell it as the field's and leave the aggregate to the slot table.
    let parent_ty = if matches!(ty, Ty::Struct(_) | Ty::Named(_) | Ty::Array(..)) {
        ty.clone()
    } else {
        match val { Operand::Var(v) => ctx.slot_ty.get(v).cloned().unwrap_or(ty.clone()), _ => ty.clone() }
    };
    let (fo, fty) = ctx.layouts.field_offset(&parent_ty, idx);
    // The aggregate's own address is what a field is read through, and a value of
    // eight bytes or less is one the slot holds as bytes like any other: reading
    // the field from the value itself would hand back the whole struct.
    let aggregate = matches!(parent_ty, Ty::Struct(_) | Ty::Named(_) | Ty::Array(..))
        || ctx.is_agg(&parent_ty) || matches!(parent_ty, Ty::I128);
    if aggregate {
        match val {
            Operand::Var(v) => { let o = ctx.slot(v); ctx.asm.lea_r64_mem(R11, Mem::BaseDisp(RBP, o)); }
            Operand::Global(g) => { ctx.global_addr(R11, g); }
            _ => return Err(format!("a field read of {val:?} has no address")),
        }
        if fty.is_float() { ctx.load_xmm0_from_mem(Mem::BaseDisp(R11, fo as i32), &fty); ctx.store_xmm0_to_slot(dest,&fty); }
        else if copies_by_bytes(&fty) {
            let doff=ctx.slot(dest);
            ctx.asm.lea_r64_mem(RSI, Mem::BaseDisp(R11, fo as i32));
            ctx.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,doff));
            ctx.asm.mov_r64_imm32(RCX, ctx.sz(&fty) as i32);
            ctx.asm.raw(&[0xF3,0xA4]);
        } else if matches!(fty, Ty::I128) {
            ctx.asm.mov_r64_mem(RAX, Mem::BaseDisp(R11, fo as i32));
            ctx.asm.mov_r64_mem(RDX, Mem::BaseDisp(R11, fo as i32+8));
            store128_pair(ctx,dest);
        } else {
            match fty { Ty::I1|Ty::I8=>{ctx.asm.mov_r8_mem(RAX,Mem::BaseDisp(R11,fo as i32)); ctx.asm.movzx_r64_r8(RAX,RAX);}, Ty::I16=>{ctx.asm.mov_r16_mem(RAX,Mem::BaseDisp(R11,fo as i32)); ctx.asm.movzx_r64_r16(RAX,RAX);}, Ty::I32=>{ctx.asm.mov_r32_mem(RAX,Mem::BaseDisp(R11,fo as i32));}, _=>{ctx.asm.mov_r64_mem(RAX,Mem::BaseDisp(R11,fo as i32));} }
            ctx.store_rax_to_slot(dest,&fty);
        }
        return Ok(());
    }
    // a scalar parent has no fields to walk: the value is the answer
    let _ = (fo,fty);
    ctx.load_val(val, &parent_ty);
    ctx.store_rax_to_slot(dest, ty);
    Ok(())
}
fn lower_insert(ctx: &mut FnCtx, dest: &str, ty: &Ty, val: &Operand, iv: &Operand, ins_ty: &Ty, idx: u32) -> Result<(),String> {
    // dest = val (agg in slot) with field idx := iv
    ctx.materialize_to_slot(dest, ty, val)?;
    let (fo, fty) = ctx.layouts.field_offset(ty, idx);
    let doff = ctx.slot(dest);
    if copies_by_bytes(&fty) {
        let tmp=TempName::new(ctx.tmp_id());
        ctx.materialize_to_slot(tmp.as_str(),&fty,iv)?;
        let toff=ctx.slot(tmp.as_str());
        ctx.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP, doff+fo as i32));
        ctx.asm.lea_r64_mem(RSI, Mem::BaseDisp(RBP, toff));
        ctx.asm.mov_r64_imm32(RCX, ctx.sz(&fty) as i32);
        ctx.asm.raw(&[0xF3,0xA4]);
        return Ok(());
    }
    if fty.is_float() { ctx.load_val(iv,&fty); ctx.store_xmm0_to_mem(Mem::BaseDisp(RBP,doff+fo as i32),&fty); return Ok(()); }
    ctx.load_val(iv,&fty);
    let m=Mem::BaseDisp(RBP,doff+fo as i32);
    match fty { Ty::I1|Ty::I8=>ctx.asm.mov_mem_r8(m,RAX), Ty::I16=>ctx.asm.mov_mem_r16(m,RAX), Ty::I32=>ctx.asm.mov_mem_r32(m,RAX), _=>ctx.asm.mov_mem_r64(m,RAX) }
    let _ = ins_ty;
    Ok(())
}
/// The operand width an atomic read-modify-write touches: the pointer's pointee,
/// never a machine word.
///
/// Every one of the three atomic lowerers reads its width from here. They used to
/// dispatch on `Ty` by hand, and `Ty::I16` was missing from two of them, so a 16-bit
/// operation silently ran as the 64-bit form: `compare_exchange` compared eight bytes
/// at a two-byte cell and either stored eight or failed on bytes the program never
/// wrote (reporting `Ok` and storing nothing), and `fetch_add(1)` on a `u16` at
/// 0xFFFF carried into the neighbouring cell. An enum rather than a match on `Ty`
/// because the arms are then exhaustive: a width added later fails to compile here
/// instead of falling into the widest form.
#[derive(Clone, Copy)]
enum AtomicWidth { W8, W16, W32, W64 }

fn atomic_width(ty: &Ty) -> AtomicWidth {
    match ty {
        Ty::I1 | Ty::I8 => AtomicWidth::W8,
        Ty::I16 => AtomicWidth::W16,
        Ty::I32 => AtomicWidth::W32,
        _ => AtomicWidth::W64,
    }
}

fn lower_atomicrmw(ctx: &mut FnCtx, dest: Option<&str>, op: &str, ptr: &Operand, val_ty: &Ty, val: &Operand) -> Result<(),String> {
    ctx.load_ptr_operand(ptr)?;
    ctx.asm.mov_r64_r64(R11, RAX);
    ctx.load_val(val, val_ty);
    // RAX = operand; xadd swaps: mem gets RAX, RAX gets old. For sub: negate operand first (-val) then xadd.
    if op=="sub" { ctx.asm.neg_r64(RAX); }
    let m = Mem::Base(R11);
    if op == "xchg" {
        match atomic_width(val_ty) {
            AtomicWidth::W8 => ctx.asm.lock_xchg_r8_mem(m, RAX),
            AtomicWidth::W16 => ctx.asm.lock_xchg_r16_mem(m, RAX),
            AtomicWidth::W32 => ctx.asm.lock_xchg_r32_mem(m, RAX),
            AtomicWidth::W64 => ctx.asm.lock_xchg_r64_mem(m, RAX),
        }
    } else {
        match atomic_width(val_ty) {
            AtomicWidth::W8 => ctx.asm.lock_xadd_r8_mem(m, RAX),
            AtomicWidth::W16 => ctx.asm.lock_xadd_r16_mem(m, RAX),
            AtomicWidth::W32 => ctx.asm.lock_xadd_r32_mem(m, RAX),
            AtomicWidth::W64 => ctx.asm.lock_xadd_r64_mem(m, RAX),
        }
    }
    if let Some(d) = dest { mask_int(ctx,val_ty,RAX); ctx.store_rax_to_slot(d,val_ty); }
    // note RAX low byte zero-extension for i8 xadd: upper bits of RAX may hold garbage? load_val masked; xadd r8 writes old byte to AL, upper preserved (masked input). ok.
    Ok(())
}
fn lower_cmpxchg(ctx: &mut FnCtx, dest: &str, ptr: &Operand, ty: &Ty, cmp: &Operand, newv: &Operand) -> Result<(),String> {
    ctx.load_ptr_operand(ptr)?;
    ctx.asm.mov_r64_r64(R11, RAX);
    let tmp=TempName::new(ctx.tmp_id()); ctx.materialize_to_slot(tmp.as_str(), ty, newv)?;
    let toff=ctx.slot(tmp.as_str());
    ctx.load_val(cmp, ty);
    ctx.asm.mov_r64_mem(RCX, Mem::BaseDisp(RBP,toff));
    match atomic_width(ty) {
        AtomicWidth::W8 => ctx.asm.cmpxchg_r8_mem(Mem::Base(R11), RCX),
        AtomicWidth::W16 => ctx.asm.cmpxchg_r16_mem(Mem::Base(R11), RCX),
        AtomicWidth::W32 => ctx.asm.cmpxchg_r32_mem(Mem::Base(R11), RCX),
        AtomicWidth::W64 => ctx.asm.cmpxchg_r64_mem(Mem::Base(R11), RCX),
    }
    let doff=ctx.slot(dest);
    ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff), RAX);
    ctx.asm.setcc_r8(cc_e(), RAX);
    ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff+8), RAX);
    Ok(())
}
fn lower_ret(ctx: &mut FnCtx, ty: &Ty, val: Option<&Operand>) -> Result<(),String> {
    if ctx.is_main {
        // return i32 in eax
        match val { Some(v) => { ctx.load_val(v,&Ty::I32); }, None => ctx.asm.xor_eax_eax() }
        ctx.asm.leave(); ctx.asm.ret();
        return Ok(());
    }
    if matches!(ty, Ty::Void) { 
        let _=fs_unused(ctx);
        emit_epilogue(ctx); return Ok(()); }
    if ty.is_float() {
        if let Some(v)=val { ctx.load_val(v,ty); }
        emit_epilogue(ctx); return Ok(());
    }
    if ctx.is_agg(ty) || matches!(ty, Ty::I128) {
        // sret: copy val -> [sret_ptr]
        if let Some(v)=val {
            let so = ctx.sret_off.expect("agg ret needs sret");
            // The value is laid out first: materializing a literal writes through
            // rdi, so the return pointer is read into it only after that is done.
            match v {
                Operand::Var(name) => { let o=ctx.slot(name); ctx.asm.lea_r64_mem(RSI, Mem::BaseDisp(RBP,o)); }
                _ => { let tmp=TempName::new(ctx.tmp_id()); ctx.materialize_to_slot(tmp.as_str(),ty,v)?; let o=ctx.slot(tmp.as_str()); ctx.asm.lea_r64_mem(RSI, Mem::BaseDisp(RBP,o)); }
            }
            ctx.asm.mov_r64_mem(RDI, Mem::BaseDisp(RBP,so));
            ctx.asm.mov_r64_imm32(RCX, ctx.sz(ty) as i32);
            ctx.asm.raw(&[0xF3,0xA4]);
            ctx.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,so));
        }
        emit_epilogue(ctx); return Ok(());
    }
    match val { Some(v)=>{ctx.load_val(v,ty);}, None=>ctx.asm.xor_eax_eax() }
    emit_epilogue(ctx);
    Ok(())
}
fn fs_unused(ctx: &FnCtx) -> i32 { ctx.frame_size }
fn emit_epilogue(ctx: &mut FnCtx) { ctx.asm.leave(); ctx.asm.ret(); }

// ================= calls =================
pub struct SigInfo { pub ret: Ty, pub params: Vec<Ty>, pub variadic: bool }
pub fn sig_of(ctx: &FnCtx, callee: &Callee, args: &[(Ty,Operand)]) -> SigInfo {
    match callee {
        Callee::Sym(name) => {
            if let Some(d) = ctx.declares.get(name.as_str()) { return SigInfo{ ret: d.ret.clone(), params: d.params.clone(), variadic: d.variadic }; }
            if let Some((r,p,v)) = ctx.defines_sig.get(name.as_str()) { return SigInfo{ ret: (*r).clone(), params: p.iter().map(|t| (**t).clone()).collect(), variadic: *v }; }
            // infer from args
            SigInfo{ ret: Ty::I64, params: args.iter().map(|(t,_)| t.clone()).collect(), variadic: false }
        }
        Callee::Reg(_) => SigInfo{ ret: Ty::I64, params: args.iter().map(|(t,_)| t.clone()).collect(), variadic: false },
    }
}
/// The C-runtime leaves, named exactly. These are the symbols the bundled
/// `std_runtime.c` / `hashmap_runtime.c` define and codegen declares: SysV
/// like libc, never the uniform busty ABI. Exact names, one by one — a
/// prefix match (`busty_map_*`) also catches a user item in a crate named
/// `map_*` (`busty_map_foo_<hash>_<n>`), whose first argument is then read
/// as a map block and segfaults. An item symbol always carries
/// `_<hash>_<n>` after its crate stem; a runtime leaf never does.
const RUNTIME_LEAVES: &[&str] = &[
    "busty_map_new", "busty_map_insert", "busty_map_get", "busty_map_contains",
    "busty_map_remove", "busty_map_len", "busty_map_or_insert", "busty_map_next",
    "busty_map_key_at", "busty_map_val_at", "busty_map_free", "busty_map_clear",
    "busty_btree_new", "busty_btree_insert", "busty_btree_get", "busty_btree_contains",
    "busty_btree_remove", "busty_btree_len", "busty_btree_key_at", "busty_btree_val_at",
    "busty_btree_free", "busty_str_replace", "busty_str_trim", "busty_str_test",
    "busty_catch_longjmp", "busty_fmt_f32", "busty_fmt_f64",
    "busty_fmt_f32_debug", "busty_fmt_f64_debug", "busty_fmt_str_spec",
    // The spec leaves beside it: each answers a heap block laid out at the
    // placeholder's flags, which the module's own helper appends and frees.
    "busty_fmt_i64_spec", "busty_fmt_u64_spec", "busty_fmt_f32_spec",
    "busty_fmt_f64_spec", "busty_fmt_bool_spec", "busty_fmt_char_spec",
    "busty_fmt_char_debug", "busty_escape_kind",
];

/// Whether this module declared `name` with the C calling convention
/// (`declare ccc …`). That is the one fact about a callee that comes from the
/// source rather than from a list of the C runtime's own leaves: a symbol an
/// `extern "C"` block named.
pub fn declares_c_abi(declares: &FxHashMap<&str, &Declare>, name: &str) -> bool {
    declares.get(name).is_some_and(|declare| declare.c_abi)
}

pub fn is_internal_busty(ctx: &FnCtx, name: &str) -> bool {
    if ctx.defines_sig.contains_key(name) { return true; }
    // A `declare ccc` names another object's C function: the module said so where
    // the declaration was written, and that word decides the convention. This is
    // the only arm that reads a fact rather than a name — the lists below are the
    // C runtime's own leaves, which no source declares.
    if declares_c_abi(ctx.declares, name) { return false; }
    // cross-object busty item symbols: declared but not defined here, name pattern <prefix>_<def> or contains ".glue_" / ".vtable" / prefix dot
    // Prefix from declares: busty symbols in IR look like busty_<stem>_<n> / busty_<stem>.glue_<n> / main handled separately.
    // libc list explicitly:
    const LIBC: &[&str] = &["malloc","realloc","free","abort","exit","printf","fprintf","snprintf","fputs","write","read","open","close","lseek","stat","fsstat","mkdir","unlink","rmdir","opendir","readdir","closedir","getenv","setenv","unsetenv","memcpy","memmove","memset","memcmp","strlen","strerror","__errno_location","fork","dup2","pipe","poll","waitpid","execvp","_exit","fmod","fmodf","__divti3","__modti3","__udivti3","__umodti3","__multi3","__fixdfti","__fixunsdfti","__fixsfti","__fixunsfti","__fixdfdi","__fixunsdfdi","__floatdidf","__floatundidf","__floattidf","__floattisf","__floatuntidf","__floatuntisf","__floatditf","__floatunditf","__fixsftdi","stderr"];
    if LIBC.contains(&name) { return false; }
    if name.starts_with("llvm.memcpy") || name.starts_with("llvm.memmove") || name.starts_with("llvm.memset") { return false; }
    if name.starts_with("busty_map_") { return false; }
    if RUNTIME_LEAVES.contains(&name) { return false; }
    // The float-formatting leaves (`busty_fmt_f32`, `busty_fmt_f64_debug`, ...)
    // are C-runtime entry points — external SysV, like the map runtime's. They
    // are matched *exactly*, one stem plus an optional `_debug` suffix: a
    // prefix match here also caught a user item in a crate named `fmt_*`
    // (`busty_fmt_format_buffer_<hash>_<n>` in the `fmt_format_buffer`
    // conformance case), whose `Display::fmt` was then called SysV-style —
    // formatter in a register where the callee expects the uniform ABI's
    // sret pointer first — and segfaulted on its first field load. An item
    // symbol always carries `_<hash>_<n>` after the crate stem; a leaf never
    // does, so the exact-stem test separates them.
    if name == "busty_fmt_f32" || name == "busty_fmt_f64"
        || name == "busty_fmt_f32_debug" || name == "busty_fmt_f64_debug" { return false; }
    // anything else (busty items, glue, fmt, unwind, panic helpers, __rust_procmacro bridge fns defined here are in defines_sig; external bridge helpers?) -> internal
    // NOTE: bridge functions defined here are in defines_sig -> internal path handles them uniformly, which is wrong for proc-macro ABI (PR2 risk, flagged).
    true
}
fn lower_call(ctx: &mut FnCtx, dest: Option<&str>, ret: &Ty, callee: &Callee, args: &[(Ty,Operand)], variadic: bool) -> Result<(),String> {
    // special intrinsics first
    match callee {
        Callee::Sym(name) if name.starts_with("llvm.memcpy") => {
            // (dst, src, len, isvolatile)
            ctx.load_ptr_operand(&args[0].1)?; ctx.asm.mov_r64_r64(R11,RAX);
            ctx.load_ptr_operand(&args[1].1)?; ctx.mov_to_reg(RSI,RAX);
            ctx.load_val(&args[2].1, &Ty::I64); ctx.mov_to_reg(RCX,RAX);
            ctx.mov_to_reg(RDI,R11);
            ctx.asm.raw(&[0xF3,0xA4]);
            if let Some(d)=dest { ctx.store_rax_to_slot(d,&Ty::Void); }
            return Ok(());
        }
        Callee::Sym(name) if name.starts_with("llvm.memmove") => {
            // (dst, src, len, isvolatile): regions may overlap, and libc's
            // `memmove` is exactly the `ptr::copy` semantics needed.
            ctx.load_ptr_operand(&args[0].1)?; ctx.mov_to_reg(RDI,RAX);
            ctx.load_ptr_operand(&args[1].1)?; ctx.mov_to_reg(RSI,RAX);
            ctx.load_val(&args[2].1, &Ty::I64); ctx.mov_to_reg(RDX,RAX);
            ctx.asm.call_sym("memmove");
            if let Some(d)=dest { ctx.store_rax_to_slot(d,&Ty::Void); }
            return Ok(());
        }
        Callee::Sym(name) if name.starts_with("llvm.memset") => {
            // (dst, value, len, isvolatile). libc's `memset` is
            // `void *memset(void *s, int c, size_t n)`, so the length is the
            // third argument and lands in `rdx`: with it in `rcx` the fourth
            // held whatever the pointer load left behind, and a
            // `write_bytes(.., 2)` filled words.
            ctx.load_ptr_operand(&args[0].1)?; ctx.mov_to_reg(RDI,RAX);
            // The fill is an `i8` whatever the pointee is; loaded at its own
            // width so the byte is the whole value, not the low byte of a
            // wider read over a one-byte slot.
            ctx.load_val(&args[1].1,&args[1].0); ctx.mov_to_reg(RSI,RAX);
            ctx.load_val(&args[2].1,&Ty::I64); ctx.mov_to_reg(RDX,RAX);
            ctx.asm.call_sym("memset");
            return Ok(());
        }
        Callee::Sym(name) if name.starts_with("llvm.umin") || name.starts_with("llvm.umax") || name.starts_with("llvm.smin") || name.starts_with("llvm.smax") => {
            ctx.load_val(&args[0].1,&args[0].0); ctx.mov_to_reg(R11,RAX);
            ctx.load_val(&args[1].1,&args[1].0);
            let lt = ctx.fresh_label(); let ld = ctx.fresh_label();
            let cc_keep_first = if name.starts_with("llvm.smax") { cc_ge() } else if name.starts_with("llvm.umin") { cc_be() } else if name.starts_with("llvm.umax") { cc_ae() } else { cc_le() };
            ctx.asm.cmp_r64_r64(R11, RAX);
            ctx.asm.jcc_label(cc_keep_first, &lt);
            ctx.asm.jmp_label(&ld);
            ctx.asm.label(&lt);
            ctx.mov_to_reg(RAX,R11);
            ctx.asm.label(&ld);
            let _=lt; let _=ld;
            if let Some(d)=dest { ctx.store_rax_to_slot(d,&args[0].0); }
            return Ok(());
        }
        Callee::Sym(name)
            if name.starts_with("llvm.fabs.")
                || name.starts_with("llvm.floor.")
                || name.starts_with("llvm.ceil.")
                || name.starts_with("llvm.sqrt.")
                || name.starts_with("llvm.trunc.")
                || name.starts_with("llvm.round.") =>
        {
            ctx.load_val(&args[0].1,&args[0].0); // xmm0
            // libc's own entry point for the intrinsic. `sqrt` is correctly
            // rounded in glibc as `sqrtsd`/`sqrtss` is, so the two agree bit for
            // bit; the rounding functions and the root alike pass a `NaN` and an
            // infinity through, which is what makes `floor` of a `NaN` a `NaN`.
            let base = name.split('.').nth(1).unwrap_or("fabs");
            let wide = !name.ends_with(".f32");
            let symbol = match (base, wide) {
                ("floor", false) => "floorf",
                ("floor", true) => "floor",
                ("ceil", false) => "ceilf",
                ("ceil", true) => "ceil",
                ("sqrt", false) => "sqrtf",
                ("sqrt", true) => "sqrt",
                // `trunc` is toward zero and `round` is half away from zero in
                // C, which is exactly what `llvm.trunc` and `llvm.round` compute:
                // neither is `rint`, whose ties go to even.
                ("trunc", false) => "truncf",
                ("trunc", true) => "trunc",
                ("round", false) => "roundf",
                ("round", true) => "round",
                (_, false) => "fabsf",
                (_, true) => "fabs",
            };
            ctx.asm.call_sym(symbol);
            if let Some(d)=dest { ctx.store_xmm0_to_slot(d,&args[0].0); }
            return Ok(());
        }
        Callee::Sym(name) if name.contains(".with.overflow.") => { return lower_overflow(ctx,dest,name,args); }
        Callee::Sym(name) if name.starts_with("llvm.cttz.") || name.starts_with("llvm.ctlz.") => { return lower_ctz(ctx,dest,name,args); }
        Callee::Sym(name) if name.starts_with("llvm.ctpop.") => { return lower_ctpop(ctx,dest,args); }
        Callee::Sym(name) if name.starts_with("llvm.") => {
            return Err(format!("unsupported llvm intrinsic {name}"));
        }
        _ => {}
    }
    let _ = variadic;
    let sig = sig_of(ctx, callee, args);
    let internal = match callee { Callee::Sym(n) => is_internal_busty(ctx,n), Callee::Reg(_) => true };
    emit_call(ctx, dest, ret, callee, args, &sig, internal)
}
fn emit_call(ctx: &mut FnCtx, dest: Option<&str>, ret: &Ty, callee: &Callee, args: &[(Ty,Operand)], sig: &SigInfo, internal: bool) -> Result<(),String> {
    let ret_agg = internal && !matches!(ret, Ty::Void) && (is_agg_ty(ret,&ctx.layouts) || matches!(ret,Ty::I128));
    let sret_needed = ret_agg;
    // Build arg plan: list of (kind) in order: Varargs handled same as SysV when external.
    // For internal: sret first (RDI), then params: agg -> ptr to temp copy (GP or stack), float -> xmm, scalar -> GP or stack.
    // For external SysV: params by class: float xmm, int/ptr GP, aggregates shouldn't occur (libc scalars) -- if they do, pass pointer? flag error for struct-by-value external (bridge risk).
    let mut gp = if sret_needed {1} else {0};
    let mut xp = 0usize;
    let mut stack_bytes: i32 = 0;
    let mut arg_class: Vec<String> = Vec::new(); // "gp","xmm","stack","aggptr_gp","aggptr_stack"
    for (aty,_) in args {
        if aty.is_float() {
            if xp < 8 { arg_class.push(format!("xmm{xp}")); xp+=1; } else { arg_class.push("stack".into()); stack_bytes+=8; }
        } else if internal && (is_agg_ty(aty,&ctx.layouts) || matches!(aty,Ty::I128)) {
            if gp < 6 { arg_class.push(format!("aggptr{gp}")); gp+=1; } else { arg_class.push("aggptr_stack".into()); stack_bytes+=8; }
        } else if !internal && (is_agg_ty(aty,&ctx.layouts) || matches!(aty,Ty::I128)) {
            return Err(format!("external call with aggregate arg {aty:?} (SysV struct-by-value not implemented; bridge risk)"));
        } else {
            if gp < 6 { arg_class.push(format!("gp{gp}")); gp+=1; } else { arg_class.push("stack".into()); stack_bytes+=8; }
        }
    }
    let total_stack = align_up(stack_bytes as u64, 16) as i32;
    // allocate outgoing args area: sub rsp,total_stack (frame already aligned before call? prologue: rsp = rbp-frame(16-aligned) -8? At function entry rsp%16==8 (return addr). push rbp -> rsp%16==0. sub frame(16-aligned) -> rsp%16==0. Before call need rsp%16==0 (callee expects rsp%16==8 after call pushes ret). So sub total_stack(16-aligned) keeps 0. Good.
    if total_stack>0 { ctx.asm.sub_rsp_imm(total_stack); }
    // sret temp
    let sret_tmp = if sret_needed { let id=ctx.tmp_id(); let t=TempName::new(id); ctx.materialize_to_slot(t.as_str(), ret, &Operand::ZeroInit)?; Some(id) } else { None };
    // materialize agg pointer args and constant float args into temps first, before
    // the register moves clobber them
    let mut arg_temps: Vec<Option<u32>> = Vec::new();
    for (aty,aop) in args.iter() {
        if internal && (is_agg_ty(aty,&ctx.layouts) || matches!(aty,Ty::I128)) {
            let id=ctx.tmp_id(); let t=TempName::new(id); ctx.materialize_to_slot(t.as_str(), aty, aop)?; arg_temps.push(Some(id));
        } else if aty.is_float() && !matches!(aop, Operand::Var(_)) {
            // `xmm0` is the only register a constant can be read into, so a constant
            // argument is put in its slot here: read later, in the register loop, it
            // would overwrite the argument already sitting in `xmm0`.
            let id=ctx.tmp_id(); let t=TempName::new(id); ctx.materialize_to_slot(t.as_str(), aty, aop)?; arg_temps.push(Some(id));
        } else { arg_temps.push(None); }
    }
    // stack args first (offsets from rsp)
    let mut stk_off: i32 = 0;
    for (i,(aty,aop)) in args.iter().enumerate() {
        match arg_class[i].as_str() {
            "stack" => {
                if aty.is_float() { ctx.load_val(aop,aty); ctx.store_xmm0_to_mem(Mem::BaseDisp(RSP,stk_off),aty); }
                else { ctx.load_val(aop,aty); ctx.asm.mov_mem_r64(Mem::BaseDisp(RSP,stk_off),RAX); }
                stk_off+=8;
            }
            "aggptr_stack" => {
                let o=ctx.tmp_off(arg_temps[i].unwrap());
                ctx.asm.lea_r64_mem(RAX, Mem::BaseDisp(RBP,o));
                ctx.asm.mov_mem_r64(Mem::BaseDisp(RSP,stk_off),RAX);
                stk_off+=8;
            }
            _ => {}
        }
    }
    // register args: load into regs using snapshot? Args are slots/constants - loading one reg into RDI etc doesn't clobber slot values; but aggptr temps use lea into target reg directly. Scalar loads use RAX temp then mov. Float loads direct xmm. Order irrelevant (sources are memory slots). BUT: loading arg1 into RSI via RAX is fine. For GP arg whose source is Var slot: load_val reads memory. Safe any order.
    let gp_regs=[RDI,RSI,RDX,RCX,R8,R9];
    for (i,(aty,aop)) in args.iter().enumerate() {
        let cls=&arg_class[i];
        if let Some(g)=cls.strip_prefix("gp") {
            let gi: usize=g.parse().unwrap(); let reg=gp_regs[gi];
            ctx.load_val(aop,aty);
            if reg!=RAX { ctx.mov_to_reg(reg,RAX); }
        } else if let Some(g)=cls.strip_prefix("aggptr").filter(|g| g.bytes().all(|b| b.is_ascii_digit()) && !g.is_empty()) {
            let gi: usize=g.parse().unwrap(); let reg=gp_regs[gi];
            let o=ctx.tmp_off(arg_temps[i].unwrap());
            ctx.asm.lea_r64_mem(reg, Mem::BaseDisp(RBP,o));
        } else if let Some(x)=cls.strip_prefix("xmm") {
            let xi: usize=x.parse().unwrap();
            // The value goes into `xmm<xi>` from its own slot: a variable's slot, or
            // the temp its constant was put in above. Reading a constant into `xmm0`
            // and then renaming it was a placeholder whose opcode arithmetic overflows
            // a byte at `xmm1`, which panicked the compiler in a debug build and wrote
            // the wrong register in a release one.
            let o = match (&arg_temps[i], aop) {
                (Some(id), _) => ctx.tmp_off(*id),
                (None, Operand::Var(v)) => ctx.slot(v),
                (None, other) => return Err(format!("float argument {other:?} has no slot")),
            };
            if matches!(aty,Ty::Float){ctx.asm.movss_xmm_mem(xi as u32,Mem::BaseDisp(RBP,o));}
            else {ctx.asm.movsd_xmm_mem(xi as u32,Mem::BaseDisp(RBP,o));}
        }
    }
    if sret_needed {
        let o=ctx.tmp_off(sret_tmp.unwrap());
        ctx.asm.lea_r64_mem(RDI, Mem::BaseDisp(RBP,o));
    }
    // callee function ptr snapshot before setting AL (call reg in R11)
    let callee_reg_prep = match callee { Callee::Reg(v) => { let o=ctx.slot(v); ctx.asm.mov_r64_mem(R11, Mem::BaseDisp(RBP,o)); true }, _=>false };
    let _=callee_reg_prep;
    // al for variadic
    let xmm_count = args.iter().filter(|(t,_)| t.is_float()).count().min(8);
    if sig.variadic || matches!(callee, Callee::Sym(n) if ["printf","fprintf","snprintf"].contains(&n.as_str())) {
        ctx.asm.mov_r64_imm32(RAX, xmm_count as i32);
    }
    match callee {
        Callee::Sym(name) => {
            // in-module defines: call internal label (same section, rel32 local fixup via label resolution at link within object: emit PLT32 reloc to symbol name? For internal (STB_LOCAL) symbols, object-local call: use label fixup to .text offset if defined here, else PLT32 sym reloc.
            if ctx.defines_sig.contains_key(name.as_str()) && !ctx.globals_set.contains(name.as_str()) {
                // same .text: use label name = sanitize? labels are per-block within fn; cross-fn labels collide. Use sym reloc PLT32 to function symbol (linker resolves locally). Correct & simple.
                ctx.asm.call_sym(name);
            } else {
                ctx.asm.call_sym(name);
            }
        }
        Callee::Reg(_) => { ctx.asm.call_reg(R11); }
    }
    if total_stack>0 { ctx.asm.add_rsp_imm(total_stack); }
    // result
    if let Some(d)=dest {
        if sret_needed {
            let t=ctx.tmp_name(sret_tmp.unwrap());
            ctx.materialize_to_slot(d, ret, &Operand::Var(t))?;
        } else if ret.is_float() {
            ctx.store_xmm0_to_slot(d, ret);
        } else if !matches!(ret,Ty::Void) {
            mask_int(ctx,ret,RAX);
            ctx.store_rax_to_slot(d, ret);
        }
    }
    Ok(())
}
fn lower_overflow(ctx: &mut FnCtx, dest: Option<&str>, name: &str, args: &[(Ty,Operand)]) -> Result<(),String> {
    // {T, i1} -> dest slot pair (lo at 0, flag at size(T))
    let ty = args[0].0.clone();
    let bits = ty.bits();
    let step = name.split('.').nth(1).unwrap_or("uadd");
    if matches!(ty, Ty::I128) {
        return lower_overflow128_full(ctx, dest, name, args);
    }
    let signed = step.starts_with('s');
    ctx.load_val(&args[1].1,&ty); ctx.mov_to_reg(RCX,RAX);
    ctx.load_val(&args[0].1,&ty);
    if bits < 64 {
        // The operands live in registers wider than the type, so the operation is
        // done in that width and the overflow is read off the result: signed says
        // the bits above the type's own must repeat its sign, unsigned says there
        // must be none.
        if signed {
            match ty { Ty::I8=>{ctx.asm.movsx_r64_r8(RAX,RAX); ctx.asm.movsx_r64_r8(RCX,RCX);}, Ty::I16=>{ctx.asm.movsx_r64_r16(RAX,RAX); ctx.asm.movsx_r64_r16(RCX,RCX);}, Ty::I32=>{ctx.asm.movsx_r64_r32(RAX,RAX); ctx.asm.movsx_r64_r32(RCX,RCX);}, _=>{} }
        }
        match step {
            "uadd"|"sadd" => ctx.asm.add_r64_r64(RAX,RCX),
            "usub"|"ssub" => ctx.asm.sub_r64_r64(RAX,RCX),
            "umul"|"smul" => ctx.asm.imul_r64_r64(RAX,RCX),
            _ => return Err(format!("overflow {step}")),
        }
        ctx.mov_to_reg(R11, RAX);
        if signed {
            match ty { Ty::I8=>ctx.asm.movsx_r64_r8(R11,R11), Ty::I16=>ctx.asm.movsx_r64_r16(R11,R11), Ty::I32=>ctx.asm.movsx_r64_r32(R11,R11), _=>{} }
            ctx.asm.cmp_r64_r64(R11, RAX);
        } else {
            ctx.asm.shr_r64_imm(R11, bits as u8);
            ctx.asm.test_r64_r64(R11, R11);
        }
        ctx.asm.mov_r64_imm32(R11, 0);
        ctx.asm.setcc_r8(cc_ne(), R11);
        mask_int(ctx,&ty,RAX);
        if let Some(d)=dest {
            let doff=ctx.slot(d);
            ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff), RAX);
            // The flag is one byte, at the field after the value: a narrow pair is
            // two to eight bytes in a slot that is eight at its floor, so an
            // eight-byte store there runs as many bytes past the slot as the type
            // is wide — into the variable the frame placed next to it, which is the
            // operand temp a `saturating_*` reads straight afterwards. R11 is a
            // safe byte store (`mov [m], r11b`): `op_rm` sets REX.R for register
            // numbers 8..15, and a byte access to rsi/rdi/rsp/rbp is only spelled
            // correctly when the REX prefix exists at all.
            ctx.asm.mov_mem_r8(Mem::BaseDisp(RBP,doff+ctx.sz(&ty) as i32), R11);
        }
        return Ok(());
    }
    let mut flag_reg_is_cf = true;
    match step {
        "uadd" => { ctx.asm.add_r64_r64(RAX,RCX); }
        "sadd" => { ctx.asm.add_r64_r64(RAX,RCX); flag_reg_is_cf=false; }
        "usub" => { ctx.asm.sub_r64_r64(RAX,RCX); }
        "ssub" => { ctx.asm.sub_r64_r64(RAX,RCX); flag_reg_is_cf=false; }
        "smul"|"umul" => {
            if step=="umul" { ctx.asm.mul_r64(RCX); ctx.mov_to_reg(RCX,RDX); flag_reg_is_cf=false; }
            else { ctx.asm.imul_r64_r64(RAX,RCX); }
        }
        _ => return Err(format!("overflow {step}")),
    }
    let lset=ctx.fresh_label(); let ldone=ctx.fresh_label();
    ctx.asm.mov_r64_imm32(R11,0);
    match step {
        "uadd"|"usub" => { ctx.asm.jcc_label(cc_b(), &lset); ctx.asm.jmp_label(&ldone); }
        "sadd"|"ssub" => { ctx.asm.jcc_label(0u8, &lset); ctx.asm.jmp_label(&ldone); }
        "umul" => {
            ctx.asm.cmp_r64_imm32(RCX,0); ctx.asm.jcc_label(cc_ne(),&lset); ctx.asm.jmp_label(&ldone);
        }
        "smul" => {
            // overflow iff the full 128-bit product is not the sign extension of
            // its low word. R11 is the flag through every arm and is cleared
            // before this match, so nothing here may write it: a copy of the
            // product left in it reads as "overflowed" on a product that fit.
            ctx.load_val(&args[1].1,&ty); ctx.mov_to_reg(RCX,RAX);
            ctx.load_val(&args[0].1,&ty);
            ctx.asm.raw(&[0x48,0xF7,0xE9]); // imul rcx : rdx:rax = rax*rcx
            ctx.mov_to_reg(R8,RAX);
            ctx.asm.cmp_r64_imm32(RAX,0);
            let la=ctx.fresh_label(); let lb=ctx.fresh_label();
            ctx.asm.jcc_label(cc_ge(),&la);
            ctx.asm.mov_r64_imm64(R8,u64::MAX);
            ctx.asm.jmp_label(&lb);
            ctx.asm.label(&la);
            ctx.asm.mov_r64_imm32(R8,0);
            ctx.asm.label(&lb);
            ctx.asm.cmp_r64_r64(RDX,R8);
            ctx.asm.jcc_label(cc_ne(),&lset);
            ctx.asm.jmp_label(&ldone);
        }
        _ => { ctx.asm.jmp_label(&ldone); }
    }
    ctx.asm.label(&lset);
    ctx.asm.mov_r64_imm32(R11,1);
    ctx.asm.label(&ldone);
    let _ = flag_reg_is_cf; let _ = ovf_label_dummy();
    if let Some(d)=dest {
        let doff=ctx.slot(d);
        mask_int(ctx,&ty,RAX);
        ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,doff), RAX);
        // One byte, for the same reason as the narrow path above: what reads the
        // flag reads a field, and a wider store than the field is a write the
        // neighbouring slot never asked for. R11 again, so the encoding rule in
        // the comment there applies to this store too.
        ctx.asm.mov_mem_r8(Mem::BaseDisp(RBP,doff+ctx.sz(&ty) as i32), R11);
    }
    Ok(())
}
fn ovf_label_dummy() {}

fn lower_overflow128_full(ctx: &mut FnCtx, dest: Option<&str>, name: &str, args: &[(Ty,Operand)]) -> Result<(),String> {
    let step = name.split('.').nth(1).unwrap_or("uadd");
    load128_pair(ctx,&args[1].1); ctx.mov_to_reg(R10,RAX); ctx.mov_to_reg(R11,RDX);
    load128_pair(ctx,&args[0].1);
    ctx.mov_to_reg(R8,RAX); ctx.mov_to_reg(R9,RDX);
    let lset=ctx.fresh_label(); let ldone=ctx.fresh_label();
    match step {
        "uadd" => {
            ctx.asm.add_r64_r64(RAX,R10); ctx.asm.adc_r64_r64(RDX,R11);
            ctx.asm.mov_r64_imm32(RSI,0);
            ctx.asm.jcc_label(cc_b(), &lset); ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lset); ctx.asm.mov_r64_imm32(RSI,1); ctx.asm.label(&ldone);
        }
        "usub" => {
            ctx.asm.sub_r64_r64(RAX,R10); ctx.asm.sbb_r64_r64(RDX,R11);
            ctx.asm.mov_r64_imm32(RSI,0);
            ctx.asm.jcc_label(cc_b(), &lset); ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lset); ctx.asm.mov_r64_imm32(RSI,1); ctx.asm.label(&ldone);
        }
        "sadd"|"ssub" => {
            if step=="sadd" { ctx.asm.add_r64_r64(RAX,R10); ctx.asm.adc_r64_r64(RDX,R11); } else { ctx.asm.sub_r64_r64(RAX,R10); ctx.asm.sbb_r64_r64(RDX,R11); }
            ctx.asm.mov_r64_imm32(RSI,0);
            if step=="sadd" {
                ctx.mov_to_reg(RCX,R9); ctx.asm.alu_rr(0x31,true,RCX,R11);
                ctx.asm.jcc_label(cc_s(), &ldone);
                ctx.mov_to_reg(RCX,R9); ctx.asm.alu_rr(0x31,true,RCX,RDX);
                ctx.asm.jcc_label(cc_s(), &lset);
                ctx.asm.jmp_label(&ldone);
            } else {
                ctx.mov_to_reg(RCX,R9); ctx.asm.alu_rr(0x31,true,RCX,R11);
                ctx.asm.jcc_label(cc_ns(), &ldone);
                ctx.mov_to_reg(RCX,R9); ctx.asm.alu_rr(0x31,true,RCX,RDX);
                ctx.asm.jcc_label(cc_s(), &lset);
                ctx.asm.jmp_label(&ldone);
            }
            ctx.asm.label(&lset); ctx.asm.mov_r64_imm32(RSI,1); ctx.asm.label(&ldone);
        }
        "umul"|"smul" => {
            // The wrapped product, and both operands, are read again after a
            // helper call, and a call may destroy every register but the frame:
            // they are kept in slots. The flag lives in RSI, which these calls
            // also destroy, so it is set on every path out of them.
            let prod = TempName::new(ctx.tmp_id()); ctx.note_tmp_size(prod.as_str(), &Ty::I128);
            let po = ctx.slot(prod.as_str());
            ctx.mov_to_reg(RDI,R8); ctx.mov_to_reg(RSI,R9); ctx.mov_to_reg(RDX,R10); ctx.mov_to_reg(RCX,R11);
            ctx.asm.call_sym("__multi3");
            ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,po), RAX);
            ctx.asm.mov_mem_r64(Mem::BaseDisp(RBP,po+8), RDX);
            let btmp = TempName::new(ctx.tmp_id()); ctx.materialize_to_slot(btmp.as_str(), &Ty::I128, &args[1].1)?;
            let atmp = TempName::new(ctx.tmp_id()); ctx.materialize_to_slot(atmp.as_str(), &Ty::I128, &args[0].1)?;
            let bo=ctx.slot(btmp.as_str()); let ao=ctx.slot(atmp.as_str());
            // A zero operand multiplies to zero, which always fits — and it is
            // the only operand value the division below cannot be asked for.
            let ldiv=ctx.fresh_label();
            let lclear=ctx.fresh_label();
            let lrestore=ctx.fresh_label();
            ctx.asm.mov_r64_mem(R8, Mem::BaseDisp(RBP,ao));
            ctx.asm.mov_r64_mem(R9, Mem::BaseDisp(RBP,ao+8));
            ctx.asm.test_r64_r64(R8,R8); ctx.asm.jcc_label(cc_ne(), &ldiv);
            ctx.asm.test_r64_r64(R9,R9); ctx.asm.jcc_label(cc_ne(), &ldiv);
            ctx.asm.jmp_label(&lclear);
            ctx.asm.label(&ldiv);
            if step=="smul" {
                // Dividing by `a == -1` would ask `__divti3` for `MIN / -1`,
                // which faults, and the answer is already known: the product is
                // `-b`, so it overflowed exactly when `b` is the minimum.
                let ldivide=ctx.fresh_label();
                ctx.asm.cmp_r64_imm32(R8, -1); ctx.asm.jcc_label(cc_ne(), &ldivide);
                ctx.asm.cmp_r64_imm32(R9, -1); ctx.asm.jcc_label(cc_ne(), &ldivide);
                ctx.asm.mov_r64_mem(R8, Mem::BaseDisp(RBP,bo));
                ctx.asm.test_r64_r64(R8,R8); ctx.asm.jcc_label(cc_ne(), &lclear);
                ctx.asm.mov_r64_mem(R8, Mem::BaseDisp(RBP,bo+8));
                ctx.asm.mov_r64_imm64(RCX, 1u64<<63);
                ctx.asm.cmp_r64_r64(R8,RCX); ctx.asm.jcc_label(cc_ne(), &lclear);
                ctx.asm.mov_r64_imm32(RSI,1);
                ctx.asm.jmp_label(&ldone);
                ctx.asm.label(&ldivide);
            }
            // Otherwise the product overflowed iff the quotient is not `b`.
            ctx.asm.mov_r64_mem(RDI, Mem::BaseDisp(RBP,po));
            ctx.asm.mov_r64_mem(RSI, Mem::BaseDisp(RBP,po+8));
            ctx.asm.mov_r64_mem(RDX, Mem::BaseDisp(RBP,ao));
            ctx.asm.mov_r64_mem(RCX, Mem::BaseDisp(RBP,ao+8));
            ctx.asm.call_sym(if step=="umul" { "__udivti3" } else { "__divti3" });
            ctx.asm.mov_r64_imm32(RSI,0);
            ctx.asm.mov_r64_mem(R8, Mem::BaseDisp(RBP,bo));
            ctx.asm.cmp_r64_r64(RAX,R8);
            ctx.asm.jcc_label(cc_ne(), &lset);
            ctx.asm.mov_r64_mem(R8, Mem::BaseDisp(RBP,bo+8));
            ctx.asm.cmp_r64_r64(RDX,R8);
            ctx.asm.jcc_label(cc_ne(), &lset);
            ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lset); ctx.asm.mov_r64_imm32(RSI,1); ctx.asm.label(&ldone);
            ctx.asm.jmp_label(&lrestore);
            ctx.asm.label(&lclear); ctx.asm.mov_r64_imm32(RSI,0);
            ctx.asm.label(&lrestore);
            ctx.asm.mov_r64_mem(RAX, Mem::BaseDisp(RBP,po));
            ctx.asm.mov_r64_mem(RDX, Mem::BaseDisp(RBP,po+8));
        }
        _ => return Err(format!("overflow128 {step}")),
    }
    if let Some(d)=dest {
        store128_pair(ctx,d);
        let doff=ctx.slot(d);
        // One byte, like the narrow path, and moved out of RSI first: a byte
        // access to rsi is only `sil` with the REX prefix, which `op_rm` emits
        // for register numbers 8..15 and not for this one — without it the same
        // ModRM byte names `dh`, and the store wrote the value's high word.
        ctx.mov_to_reg(R11, RSI);
        ctx.asm.mov_mem_r8(Mem::BaseDisp(RBP,doff+16), R11);
    }
    Ok(())
}

/// The population count, in the same shape as the two zero counts beside it.
///
/// `popcnt` is an SSE4.2 instruction, so emitting it unconditionally would be a
/// wrong answer on a machine that lacks it; this is the portable carry-save
/// arithmetic instead — five masked-add stages over the whole width, no branch,
/// no table and no CPU feature to detect. The mask stages are the standard
/// 64-bit ones (0x55…, 0x33…, 0x0F…); the final mask trims the per-byte sums at
/// 0x7F, which is the most a byte of a 64-bit input can contribute.
fn lower_ctpop(ctx: &mut FnCtx, dest: Option<&str>, args: &[(Ty,Operand)]) -> Result<(),String> {
    let ty = args[0].0.clone();
    let bits = ty.bits();
    // One register's worth of the five stages. `t` and `u` are scratch.
    let popcount = |asm: &mut crate::native::x64::Asm, v: u32, t: u32, u: u32| {
        asm.mov_r64_r64(t, v);
        asm.shr_r64_imm(t, 1);
        asm.mov_r64_imm64(u, 0x5555_5555_5555_5555);
        asm.and_r64_r64(t, u);
        asm.sub_r64_r64(v, t);
        asm.mov_r64_imm64(u, 0x3333_3333_3333_3333);
        asm.mov_r64_r64(t, v);
        asm.and_r64_r64(t, u);
        asm.shr_r64_imm(v, 2);
        asm.and_r64_r64(v, u);
        asm.add_r64_r64(v, t);
        asm.mov_r64_r64(t, v);
        asm.shr_r64_imm(t, 4);
        asm.add_r64_r64(v, t);
        asm.mov_r64_imm64(u, 0x0F0F_0F0F_0F0F_0F0F);
        asm.and_r64_r64(v, u);
        asm.mov_r64_r64(t, v);
        asm.shr_r64_imm(t, 8);
        asm.add_r64_r64(v, t);
        asm.mov_r64_r64(t, v);
        asm.shr_r64_imm(t, 16);
        asm.add_r64_r64(v, t);
        asm.mov_r64_r64(t, v);
        asm.shr_r64_imm(t, 32);
        asm.add_r64_r64(v, t);
        asm.and_r64_imm32(v, 0x7F);
    };
    if matches!(ty, Ty::I128) {
        load128_pair(ctx, &args[0].1);
        // The two halves are counted separately and summed: the stages above are
        // 64-bit, and a 128-bit value is two of them in this backend.
        popcount(&mut ctx.asm, RAX, R8, R9);
        popcount(&mut ctx.asm, RDX, R8, R9);
        ctx.asm.add_r64_r64(RAX, RDX);
        ctx.asm.xor_r64_r64(RDX, RDX);
        if let Some(d) = dest { store128_pair(ctx, d); }
        return Ok(());
    }
    ctx.load_val(&args[0].1, &ty);
    // A narrow receiver is widened into the register, and a signed one sign-extends:
    // `(-1i8).count_ones()` is 8, so the width's mask decides what is counted.
    if bits < 64 { ctx.asm.and_r64_imm32(RAX, if bits >= 32 { -1 } else { (1i32 << bits) - 1 }); }
    popcount(&mut ctx.asm, RAX, R8, R9);
    if let Some(d) = dest { ctx.store_rax_to_slot(d, &ty); }
    Ok(())
}

fn lower_ctz(ctx: &mut FnCtx, dest: Option<&str>, name: &str, args: &[(Ty,Operand)]) -> Result<(),String> {
    let ty=args[0].0.clone();
    let bits = ty.bits();
    let trailing = name.starts_with("llvm.cttz");
    if matches!(ty,Ty::I128) {
        load128_pair(ctx,&args[0].1);
        if trailing {
            let llo=ctx.fresh_label(); let lzero=ctx.fresh_label(); let ldone=ctx.fresh_label();
            ctx.asm.test_r64_r64(RAX,RAX);
            ctx.asm.jcc_label(cc_ne(), &llo);
            ctx.asm.test_r64_r64(RDX,RDX);
            ctx.asm.jcc_label(cc_e(), &lzero);
            ctx.asm.bsf_r64_r64(RAX, RDX);
            ctx.asm.add_r64_imm32(RAX, 64);
            ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&llo);
            ctx.asm.bsf_r64_r64(RAX, RAX);
            ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lzero);
            ctx.asm.mov_r64_imm32(RAX, 128);
            ctx.asm.label(&ldone);
            ctx.asm.xor_r64_r64(RDX, RDX);
        } else {
            let lhi=ctx.fresh_label(); let lzero=ctx.fresh_label(); let ldone=ctx.fresh_label();
            ctx.asm.test_r64_r64(RDX,RDX);
            ctx.asm.jcc_label(cc_ne(), &lhi);
            ctx.asm.test_r64_r64(RAX,RAX);
            ctx.asm.jcc_label(cc_e(), &lzero);
            ctx.asm.bsr_r64_r64(RAX, RAX);
            ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lhi);
            ctx.asm.bsr_r64_r64(RAX, RDX);
            ctx.asm.add_r64_imm32(RAX, 64);
            ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lzero);
            ctx.asm.mov_r64_imm32(RAX, 128);
            ctx.asm.label(&ldone);
            ctx.asm.xor_r64_r64(RDX, RDX);
        }
        if let Some(d)=dest { store128_pair(ctx,d); }
        return Ok(());
    }
    ctx.load_val(&args[0].1,&ty);
    if bits < 64 { ctx.asm.and_r64_imm32(RAX, if bits >= 31 { -1 } else { (1i32 << bits) - 1 }); }
    let lzero=ctx.fresh_label(); let ldone=ctx.fresh_label();
    if trailing {
        ctx.asm.bsf_r64_r64(RAX,RAX);
        ctx.asm.jcc_label(cc_e(), &lzero);
        ctx.asm.jmp_label(&ldone);
    } else {
        // The scan runs on a register wider than the type, so the leading zeros of
        // a narrow value are the register's, less the one past the type's width.
        ctx.asm.bsr_r64_r64(RAX,RAX);
        ctx.asm.jcc_label(cc_e(), &lzero);
        if bits < 64 {
            ctx.asm.mov_r64_imm32(RCX, (bits - 1) as i32);
            ctx.asm.sub_r64_r64(RCX, RAX);
            ctx.mov_to_reg(RAX, RCX);
        } else {
            ctx.asm.mov_r64_imm32(RCX, 63);
            ctx.asm.sub_r64_r64(RCX, RAX);
            ctx.mov_to_reg(RAX, RCX);
        }
        ctx.asm.jmp_label(&ldone);
    }
    ctx.asm.label(&lzero);
    ctx.asm.mov_r64_imm32(RAX, bits as i32);
    ctx.asm.label(&ldone);
    if let Some(d)=dest { ctx.store_rax_to_slot(d,&ty); }
    Ok(())
}
fn lower_icmp128(ctx: &mut FnCtx, dest: &str, pred: &str, a: &Operand, b: &Operand) -> Result<(),String> {
    // a -> rax:rdx, b -> r10:r11; the high word decides an ordering unless the two
    // high words are equal, in which case the low words do.
    load128_pair(ctx,b); ctx.mov_to_reg(R10,RAX); ctx.mov_to_reg(R11,RDX);
    load128_pair(ctx,a);
    let ldone = ctx.fresh_label();
    // When the high words are equal the low words decide as *unsigned*
    // magnitudes, signed predicates included: the sign of a 128-bit value
    // lives in its high word, so `slt` over `(hi=0, lo=u64::MAX)` against
    // zero is false, which a signed low compare answered true.
    let (cc_low, cc_high) = match pred {
        "ult" => (cc_b(), cc_b()), "ule" => (cc_be(), cc_be()),
        "ugt" => (cc_a(), cc_a()), "uge" => (cc_ae(), cc_ae()),
        "slt" => (cc_b(), cc_l()), "sle" => (cc_be(), cc_le()),
        "sgt" => (cc_a(), cc_g()), "sge" => (cc_ae(), cc_ge()),
        _ => (cc_e(), cc_e()),
    };
    match pred {
        "eq" | "ne" => {
            ctx.mov_to_reg(R8, RAX);               // r8 = lo_a ^ lo_b
            ctx.mov_to_reg(R9, RDX);               // r9 = hi_a ^ hi_b
            ctx.asm.alu_rr(0x31, true, R8, R10);
            ctx.asm.alu_rr(0x31, true, R9, R11);
            ctx.asm.alu_rr(0x09, true, R8, R9);    // or  r8, r9
            ctx.asm.cmp_r64_imm32(R8, 0);
            ctx.asm.mov_r64_imm32(RAX, 0);
            ctx.asm.setcc_r8(if pred == "eq" { cc_e() } else { cc_ne() }, RAX);
        }
        _ => {
            let lhi = ctx.fresh_label();
            ctx.asm.cmp_r64_r64(RDX, R11);
            ctx.asm.jcc_label(cc_ne(), &lhi);
            ctx.asm.cmp_r64_r64(RAX, R10);
            ctx.asm.mov_r64_imm32(RAX, 0);
            ctx.asm.setcc_r8(cc_low, RAX);
            ctx.asm.jmp_label(&ldone);
            ctx.asm.label(&lhi);
            ctx.asm.mov_r64_imm32(RAX, 0);
            ctx.asm.setcc_r8(cc_high, RAX);
        }
    }
    ctx.asm.label(&ldone);
    ctx.store_rax_to_slot(dest,&Ty::I1);
    Ok(())
}
fn lower_binop128(ctx: &mut FnCtx, dest: &str, op: &str, ty: &Ty, a: &Operand, b: &Operand) -> Result<(),String> {
    let _=ty;
    match op {
        "add"|"sub" => {
            load128_pair(ctx,b); ctx.mov_to_reg(R10,RAX); ctx.mov_to_reg(R11,RDX);
            load128_pair(ctx,a);
            if op=="add" { ctx.asm.add_r64_r64(RAX,R10); ctx.asm.adc_r64_r64(RDX,R11); }
            else { ctx.asm.sub_r64_r64(RAX,R10); ctx.asm.sbb_r64_r64(RDX,R11); }
            store128_pair(ctx,dest); Ok(())
        }
        "mul" => {
            load128_pair(ctx,a); ctx.mov_to_reg(R8,RAX); ctx.mov_to_reg(R9,RDX);
            load128_pair(ctx,b); ctx.mov_to_reg(R10,RAX); ctx.mov_to_reg(RSI,RDX);
            // low 128 of a 128x128 product: lo_a*lo_b, plus the carries of
            // hi_a*lo_b and lo_a*hi_b in the high word.
            ctx.mov_to_reg(RAX, R8); ctx.asm.mul_r64(R10);
            ctx.mov_to_reg(R11, RDX);
            ctx.mov_to_reg(RAX, R9); ctx.asm.mul_r64(R10); ctx.asm.add_r64_r64(R11, RAX);
            ctx.mov_to_reg(RAX, R8); ctx.asm.mul_r64(RSI); ctx.asm.add_r64_r64(R11, RAX);
            ctx.mov_to_reg(RDX, R11);
            ctx.mov_to_reg(RAX, R8); ctx.asm.imul_r64_r64(RAX, R10);
            store128_pair(ctx,dest);
            Ok(())
        }
        "udiv"|"sdiv"|"urem"|"srem" => {
            let fname = match op { "udiv"=>"__udivti3", "urem"=>"__umodti3", "sdiv"=>"__divti3", _=>"__modti3" };
            call_libgcc128(ctx,fname,a,b)?;
            store128_pair(ctx,dest); Ok(())
        }
        "shl"|"lshr"|"ashr" => lower_shift128(ctx,dest,op,a,b),
        "and"|"or"|"xor" => {
            load128_pair(ctx,b); ctx.mov_to_reg(R10,RAX); ctx.mov_to_reg(R11,RDX);
            load128_pair(ctx,a);
            match op { "and"=>{ctx.asm.alu_rr(0x21,true,RAX,R10); ctx.asm.alu_rr(0x21,true,RDX,R11);}, "or"=>{ctx.asm.alu_rr(0x09,true,RAX,R10); ctx.asm.alu_rr(0x09,true,RDX,R11);}, _=>{ctx.asm.alu_rr(0x31,true,RAX,R10); ctx.asm.alu_rr(0x31,true,RDX,R11);} }
            store128_pair(ctx,dest); Ok(())
        }
        _ => Err(format!("binop128 {op}")),
    }
}
fn lower_shift128(ctx: &mut FnCtx, dest: &str, op: &str, a: &Operand, b: &Operand) -> Result<(),String> {
    // The count is a 128-bit value masked to seven bits; the two words move as a
    // pair, and a count of 64 or more moves every bit from one word to the other.
    load128_pair(ctx,b);
    ctx.asm.and_r64_imm32(RAX,127);
    ctx.mov_to_reg(RCX,RAX);
    load128_pair(ctx,a);                 // rax = lo, rdx = hi
    let lzero = ctx.fresh_label();
    let lbig = ctx.fresh_label();
    let ldone = ctx.fresh_label();
    ctx.asm.test_r64_r64(RCX,RCX);
    ctx.asm.jcc_label(cc_e(), &lzero);
    ctx.asm.cmp_r64_imm32(RCX,64);
    ctx.asm.jcc_label(cc_ae(), &lbig);
    match op {
        "shl" => {
            ctx.mov_to_reg(R8, RAX); ctx.mov_to_reg(R10, RCX);
            ctx.asm.shl_cl(RDX);
            ctx.asm.mov_r64_imm32(R9,64); ctx.asm.sub_r64_r64(R9,RCX); ctx.mov_to_reg(RCX,R9);
            ctx.mov_to_reg(RAX,R8); ctx.asm.shr_cl(RAX);
            ctx.asm.alu_rr(0x09,true,RDX,RAX);
            ctx.mov_to_reg(RAX,R8); ctx.mov_to_reg(RCX,R10); ctx.asm.shl_cl(RAX);
        }
        "lshr" => {
            ctx.mov_to_reg(R8, RDX); ctx.mov_to_reg(R10, RCX);
            ctx.asm.shr_cl(RAX);
            ctx.asm.mov_r64_imm32(R9,64); ctx.asm.sub_r64_r64(R9,RCX); ctx.mov_to_reg(RCX,R9);
            ctx.mov_to_reg(R11,R8); ctx.asm.shl_cl(R11);
            ctx.asm.alu_rr(0x09,true,RAX,R11);
            ctx.mov_to_reg(RCX,R10); ctx.mov_to_reg(RDX,R8); ctx.asm.shr_cl(RDX);
        }
        "ashr" => {
            ctx.mov_to_reg(R8, RDX); ctx.mov_to_reg(R10, RCX);
            ctx.asm.sar_cl(RAX);
            ctx.asm.mov_r64_imm32(R9,64); ctx.asm.sub_r64_r64(R9,RCX); ctx.mov_to_reg(RCX,R9);
            ctx.mov_to_reg(R11,R8); ctx.asm.shl_cl(R11);
            ctx.asm.alu_rr(0x09,true,RAX,R11);
            ctx.mov_to_reg(RCX,R10); ctx.mov_to_reg(RDX,R8); ctx.asm.sar_cl(RDX);
        }
        _ => return Err(format!("shift128 {op}")),
    }
    ctx.asm.jmp_label(&ldone);
    ctx.asm.label(&lbig);
    ctx.asm.sub_r64_imm32(RCX,64);
    match op {
        "shl" => { ctx.asm.mov_r64_r64(RDX,RAX); ctx.asm.shl_cl(RDX); ctx.asm.xor_eax_eax(); }
        "lshr" => { ctx.asm.mov_r64_r64(RAX,RDX); ctx.asm.shr_cl(RAX); ctx.asm.xor_r64_r64(RDX,RDX); }
        "ashr" => {
            ctx.mov_to_reg(R10, RCX);
            ctx.asm.mov_r64_r64(RAX,RDX);
            ctx.asm.sar_cl(RAX);                 // lo = hi >> count'
            ctx.mov_to_reg(R11, RAX);
            ctx.mov_to_reg(RCX, R10);
            ctx.asm.mov_r64_imm32(RCX, 63);
            ctx.asm.sar_cl(RDX);                 // hi = sign of hi
            ctx.mov_to_reg(RAX, R11);
        }
        _ => return Err(format!("shift128 {op}")),
    }
    ctx.asm.label(&lzero);
    ctx.asm.label(&ldone);
    store128_pair(ctx,dest);
    Ok(())
}

#[cfg(test)]
mod c_abi_tests {
    use super::{declares_c_abi, parse_module};

    /// `declare ccc` is the fact the native encoder reads to call a symbol with
    /// SysV, and it is read from the text rather than guessed from the name: the
    /// same module with and without the word answers differently, so a refactor
    /// that stops writing `ccc` — or stops reading it — reddens one of these.
    #[test]
    fn a_declare_that_names_the_c_convention_is_external() {
        let module = parse_module("declare ccc i32 @abs(i32 noundef)\n").expect("the module parses");
        assert!(module.declares[0].c_abi, "the `ccc` word reached the declaration");
        assert_eq!(module.declares[0].name, "abs");
        let declares = module.declares.iter().map(|d| (d.name.as_str(), d)).collect();
        assert!(declares_c_abi(&declares, "abs"), "the declaration names the C convention");
    }

    /// The same declaration without the word is this compiler's own calling
    /// convention — which is what a call to a Rust item of another object looks
    /// like — so the marker is the whole difference.
    #[test]
    fn a_plain_declare_is_this_compilers_own_convention() {
        let module = parse_module("declare i32 @abs(i32 noundef)\n").expect("the module parses");
        assert!(!module.declares[0].c_abi);
        let declares = module.declares.iter().map(|d| (d.name.as_str(), d)).collect();
        assert!(!declares_c_abi(&declares, "abs"));
    }

    /// The `ccc` word is read only where a declaration starts: a name that merely
    /// contains it (`cccx`) is an ordinary symbol, not a marked one.
    #[test]
    fn the_word_is_a_token_not_a_prefix() {
        let module = parse_module("declare i32 @cccx(i32 noundef)\n").expect("the module parses");
        assert_eq!(module.declares[0].name, "cccx");
        assert!(!module.declares[0].c_abi);
    }
}

#[cfg(test)]
mod redefinition_tests {
    use super::parse_module;

    /// `clang -c` answers each of these modules with `error: invalid redefinition of
    /// function 'x'`. This reader accepted all of them and emitted the symbol twice
    /// (BUST-245), so each shape is pinned: a later refactor that goes back to
    /// recording both entries reddens one of these.
    fn refuses(text: &str, already: &str) {
        let err = parse_module(text).err().unwrap_or_else(|| panic!("the module parsed: {text}"));
        assert!(err.contains("invalid redefinition of function '@x'"), "{err}");
        assert!(err.contains(already), "{err}");
    }

    #[test]
    fn a_second_define_of_a_name_is_refused() {
        refuses(
            "define internal void @x(ptr %f) {\nentry:\n  ret void\n}\n\
             define internal void @x(ptr %f) {\nentry:\n  ret void\n}\n",
            "already defines it",
        );
    }
    /// The shape that bit the format runtime: a `declare` hoisted above the block
    /// that defines the same leaf.
    #[test]
    fn a_define_of_a_declared_name_is_refused() {
        refuses(
            "declare ptr @x(ptr)\n\
             define internal ptr @x(ptr %f) {\nentry:\n  ret ptr %f\n}\n",
            "already declares it",
        );
    }
    /// The reverse order, which nothing emits today and nothing may quietly accept.
    #[test]
    fn a_declare_of_a_defined_name_is_refused() {
        refuses(
            "define internal void @x(ptr %f) {\nentry:\n  ret void\n}\n\
             declare void @x(ptr)\n",
            "already defines it",
        );
    }
    #[test]
    fn a_second_declare_of_a_name_is_refused() {
        refuses("declare ptr @x(ptr)\ndeclare ptr @x(ptr)\n", "already declares it");
    }
    /// The check is on the name, not on the shape or the order: distinct names
    /// keep both an undeclared define and a declared-and-defined neighbour.
    #[test]
    fn distinct_names_keep_their_entries() {
        let module = parse_module(
            "declare ptr @a(ptr)\n\
             define internal ptr @b(ptr %f) {\nentry:\n  ret ptr %f\n}\n\
             define internal ptr @a_impl(ptr %f) {\nentry:\n  ret ptr %f\n}\n",
        )
        .expect("distinct names assemble");
        assert_eq!(module.declares.len(), 1);
        assert_eq!(module.defines.len(), 2);
    }
}

#[cfg(test)]
mod prefix_tests {
    use super::RUNTIME_LEAVES;

    #[test]
    fn runtime_leaves_are_exact_names() {
        for leaf in RUNTIME_LEAVES {
            assert!(leaf.starts_with("busty_"), "{leaf}");
        }
        // A user item in a crate named `map_*` / `btree_*` / `catch_*` mints
        // `busty_<crate>_<def>`: none of those is a runtime leaf, or the
        // native backend calls it SysV-style and segfaults (BUST-161).
        for item in [
            "busty_map_foo_12",
            "busty_btree_bar_7",
            "busty_catch_baz_3",
            "busty_fmt_format_buffer_42",
            "busty_str_replace_more_9",
        ] {
            assert!(!RUNTIME_LEAVES.contains(&item), "{item} must not classify as a runtime leaf");
        }
        for leaf in ["busty_map_new", "busty_btree_insert", "busty_catch_longjmp", "busty_str_replace"] {
            assert!(RUNTIME_LEAVES.contains(&leaf), "{leaf} must classify as a runtime leaf");
        }
    }
}

#[cfg(test)]
mod split_top_tests {
    use super::{split_top, split_top_unicode};
    #[test]
    fn ascii_fast_path_matches_char_loop() {
        let cases = [
            "", ",", "a,b", "a, ,b", "{i64, i64}, i32", "[2 x {i64, i64}], i8",
            "call void @f(i64 1, i32 2), !dbg", "\"a,b\", i8", "\"a\\\",b\", i8",
            "(ptr @g, i64 0), i8", "i64 5; i32 6", "ü, i8", "%x, %y", "\\,a",
        ];
        for c in cases {
            for sep in [',', ';', 'ü'] {
                assert_eq!(split_top(c, sep), split_top_unicode(c, sep), "case {c:?} sep {sep:?}");
            }
        }
    }
}
