//! Native streaming x86-64 ELF64 backend (Route B): transpile the existing
//! `module_text` LLVM IR dialect to machine code in-process. Zero `llc`
//! spawns, zero libLLVM linking. Memory is O(largest single item): one
//! module text + one object buffer, both dropped per item.
pub mod ar;
pub mod direct;
pub mod elf64;
pub mod lower;
pub mod x64;

use super::{Backend, CodegenItem, Object};
use elf64::*;
use lower::*;

pub struct NativeBackend {
    // The LLVM-text shell this backend reads its module text through, built
    // once: rebuilding it (and cloning the triple/prefix strings) on every
    // item was pure per-item overhead.
    shell: super::LlvmBackend,
    // Reused module-text buffer: one item's text is consumed (parsed) by
    // `build_object` before the next item overwrites it, so the capacity
    // is allocated once for the whole crate instead of per item.
    buf: String,
    /// Whether the crate is a shared object; see [`build_object_for_module`].
    shared: bool,
}
impl NativeBackend {
    pub fn new(triple: impl Into<String>, opt_level: u8, prefix: impl Into<String>) -> NativeBackend {
        let shell = super::LlvmBackend::new(triple.into(), opt_level, prefix.into());
        NativeBackend { shell, buf: String::new(), shared: false }
    }
    pub fn with_llvm(triple: impl Into<String>, opt_level: u8, prefix: impl Into<String>) -> NativeBackend { Self::new(triple, opt_level, prefix) }
    /// The crate is a shared object (`dylib`, `cdylib`, `proc-macro`): every
    /// global it does not define is read through the global offset table.
    pub fn shared(mut self) -> NativeBackend { self.shared = true; self }
}

/// Emit one object from IR text. Exported for tests / driver reuse.
pub fn build_object(module_text: &str) -> Result<Vec<u8>, String> {
    build_object_from_module(parse_module(module_text)?)
}

/// The same, for a module whose crate is a shared object.
pub fn build_object_shared(module_text: &str) -> Result<Vec<u8>, String> {
    build_object_for_module(parse_module(module_text)?, true)
}

/// Emit one object from an already-parsed module: the shape a direct emitter
/// hands the lowerer, so no IR text has to be written and read back.
///
/// What the module has to carry, for a caller that builds one without the text
/// writer — the tables the lowerer resolves through, and what a missing row
/// means for each:
///
/// - `named`: every type a body, a global or another row names, because a
///   `Ty::Named` with no row lays out as zero bytes at alignment one, silently.
/// - `globals`: every global the bodies *name*, including one this module does
///   not define — `@stderr` arrives as `Init::External` — since a store or a
///   load reaches the symbol by name and the object has to export it.
/// - `declares`: one per call target, with the signature the call passes, which
///   is what binds `STT_FUNC` to the name below.
/// - `defines`: bodies in emission order, each with its blocks in order, the
///   first label `entry` when the body names none.
///
/// The store-width self-check runs here rather than on the text, so a module
/// built directly is held to the same widths as one that was parsed.
pub fn build_object_from_module(mut module: Module) -> Result<Vec<u8>, String> {
    build_object_for_module(module, false)
}

/// The same, for an artifact whose symbols the loader may place anywhere: a
/// `dylib`, a `cdylib` or a proc-macro dylib. The one difference is how a global
/// the object does not define is addressed — through the global offset table
/// rather than PC-relatively — because `ld` refuses a `PC32` against a symbol a
/// shared object merely imports.
pub fn build_object_for_module(mut module: Module, shared: bool) -> Result<Vec<u8>, String> {
    check_store_widths(&module)?;
    // Move (not clone) the named-type table into the layouts: nothing
    // below reads `module.named` again.
    let layouts = Layouts { named: std::mem::take(&mut module.named) };
    // Borrowed views over the parsed module: lowering only reads
    // signatures, so no per-item deep clone of every declare/define.
    let mut declares: FxHashMap<&str, &Declare> = FxHashMap::with_capacity_and_hasher(module.declares.len(), Default::default());
    for d in &module.declares { declares.insert(d.name.as_str(), d); }
    let mut defines_sig: FxHashMap<&str, (&Ty, Vec<&Ty>, bool)> = FxHashMap::with_capacity_and_hasher(module.defines.len(), Default::default());
    for d in &module.defines {
        let ps: Vec<&Ty> = d.params.iter().map(|(t, _)| t).collect();
        defines_sig.insert(d.name.as_str(), (&d.ret, ps, false));
    }
    // The object's own names, borrowed from the module and indexed once: which of
    // them are globals (the lowerer's question about a call target) and which the
    // object carries at all (the symbol pass's question about a reference). The
    // symbol table used to answer the second with a `(section, offset)` map whose
    // values nobody read, plus a linear scan of every symbol already emitted for
    // each referenced name; both are one hash lookup into this set.
    let mut globals_set: FxHashSet<&str> = FxHashSet::with_capacity_and_hasher(module.globals.len(), Default::default());
    let mut carries: FxHashSet<&str> = FxHashSet::with_capacity_and_hasher(module.globals.len() + module.defines.len(), Default::default());
    let mut defined_globals: FxHashSet<&str> = FxHashSet::with_capacity_and_hasher(module.globals.len(), Default::default());
    for g in &module.globals {
        globals_set.insert(g.name.as_str());
        carries.insert(g.name.as_str());
        if !matches!(g.init, Init::External) {
            defined_globals.insert(g.name.as_str());
        }
    }

    let mut text: Vec<u8> = Vec::new();
    let mut rodata: Vec<u8> = Vec::new();
    let mut relas_text: Vec<Reloc> = Vec::new();
    let mut relas_rodata: Vec<Reloc> = Vec::new();
    let mut relas_data: Vec<Reloc> = Vec::new();
    let mut syms: Vec<Symbol> = Vec::with_capacity(module.globals.len() + module.defines.len() + module.declares.len());

    // sections (user order): 0=.text 1=.rodata 2=.data 3=.bss 4=.note.GNU-stack
    // globals first: classify
    let mut data_init: Vec<u8> = Vec::new(); // bytes for .data (nonzero/non-weak globals with init + weak globals)
    // rodata: private constants + vtable tables (private constant [N x ptr])
    // data: linkonce_odr globals (weak) must be initialized; internal/private non-const globals -> .data
    for g in &module.globals {
        if matches!(g.init, Init::External) { continue; }
        let is_weak = g.linkage == "linkonce_odr";
        let is_ro = g.kind == "constant";
        let (sec_idx, sec_buf) = if is_ro { (1usize, &mut rodata) } else { (2usize, &mut data_init) };
        // A global starts at its own alignment. The section's is 8 and a global's
        // bytes are appended back to back, so without this a pointer array placed
        // behind an odd-length blob would start one byte off — a value nothing in
        // the program can see, but an address the type says is aligned and is not.
        let align = layouts.size_align(&g.ty, &mut Vec::new()).1.max(1);
        while sec_buf.len() as u64 % align != 0 {
            sec_buf.push(0);
        }
        let off = sec_buf.len() as u64;
        let before_ro = relas_rodata.len(); let before_data = relas_data.len();
        sec_buf.extend(emit_global_init(g, &layouts, &mut relas_rodata, &mut relas_data, sec_idx)?);
        for r in relas_rodata.iter_mut().skip(before_ro) { r.offset += off as u32; }
        for r in relas_data.iter_mut().skip(before_data) { r.offset += off as u32; }
        carries.insert(g.name.as_str());
        let bind = if is_weak { STB_WEAK } else if g.linkage == "private" || g.linkage == "internal" { STB_LOCAL } else { STB_GLOBAL };
        syms.push(Symbol { name: g.name.clone(), bind, ty: STT_OBJECT, section: Some(sec_idx), value: off, size: global_size(g, &layouts), weak: is_weak });
    }
    // external globals (stderr): undefined global object symbol (shndx 0)
    for g in &module.globals {
        if matches!(g.init, Init::External) {
            syms.push(Symbol { name: g.name.clone(), bind: STB_GLOBAL, ty: STT_OBJECT, section: None, value: 0, size: 8, weak: false });
        }
    }
    // defined functions
    for def in &module.defines {
        let off = text.len() as u64;
        let lowered = lower_define(def, &layouts, &declares, &defines_sig, &globals_set, &defined_globals, shared)?;
        let base = text.len() as u32;
        text.extend_from_slice(&lowered.code);
        for mut r in lowered.relocs { r.offset += base; relas_text.push(r); }
        carries.insert(def.name.as_str());
        let bind = if def.linkage == "linkonce_odr" { STB_WEAK } else if def.linkage == "internal" || def.linkage == "private" { STB_LOCAL } else { STB_GLOBAL };
        syms.push(Symbol { name: def.name.clone(), bind, ty: STT_FUNC, section: Some(0), value: off, size: lowered.func_size, weak: def.linkage == "linkonce_odr" });
    }
    // declared (undefined) symbols referenced: collect from relocs + declares
    let mut referenced: FxHashSet<&str> = FxHashSet::default();
    for r in relas_text.iter().chain(relas_rodata.iter()).chain(relas_data.iter()) { referenced.insert(r.sym.as_str()); }
    for name in referenced {
        if carries.contains(name) { continue; }
        // function or object? decides STT; use declare lookup
        let ty = if declares.contains_key(name) { STT_FUNC } else if globals_set.contains(name) { STT_OBJECT } else { STT_FUNC };
        syms.push(Symbol { name: name.to_string(), bind: STB_GLOBAL, ty, section: None, value: 0, size: 0, weak: false });
    }
    // Also ensure every declare that is called gets a symbol even if reloc recorded under canonical name (calls already reloc). Done via relas.

    let mut b = ElfBuilder::new();
    b.add_section(Section { name: ".text".into(), ty: SHT_PROGBITS, flags: SHF_ALLOC | SHF_EXECINSTR, data: text, entsize: 0, link: 0, info: 0, align: 16 });
    b.add_section(Section { name: ".rodata".into(), ty: SHT_PROGBITS, flags: SHF_ALLOC, data: rodata, entsize: 0, link: 0, info: 0, align: 8 });
    b.add_section(Section { name: ".data".into(), ty: SHT_PROGBITS, flags: SHF_ALLOC | SHF_WRITE, data: data_init, entsize: 0, link: 0, info: 0, align: 8 });
    b.add_section(Section { name: ".bss".into(), ty: SHT_NOBITS, flags: SHF_ALLOC | SHF_WRITE, data: Vec::new(), entsize: 0, link: 0, info: 0, align: 8 });
    b.add_section(Section { name: ".note.GNU-stack".into(), ty: 7, flags: 0, data: Vec::new(), entsize: 0, link: 0, info: 0, align: 0 });
    b.symbols = syms;
    b.text_relocs = relas_text;
    b.rodata_relocs = relas_rodata;
    b.data_relocs = relas_data;
    Ok(b.build())
}
fn global_size(g: &Global, layouts: &Layouts) -> u64 {
    match &g.init {
        Init::Str(b) => b.len() as u64,
        Init::PtrList(l) => (l.len() * 8) as u64,
        Init::Arr(elem, elements) => layouts.size_align(elem, &mut Vec::new()).0 * elements.len() as u64,
        Init::Bytes(bytes) => bytes.len() as u64,
        _ => { let mut s = Vec::new(); layouts.size_align(&g.ty, &mut s).0 }
    }
}

/// The bytes of one constant of `ty`, and the relocations its address members
/// need. `base` is where the constant sits in its section, so a member's reloc
/// lands at the member's own offset.
fn init_bytes(ty: &lower::Ty, init: &Init, base: u64, relas: &mut Vec<Reloc>, layouts: &Layouts) -> Result<Vec<u8>, String> {
    let (size, _) = layouts.size_align(ty, &mut Vec::new());
    match init {
        // An external global is storage some other object provides, so this one
        // emits nothing for it. `null` is a value — a null pointer — and its bytes
        // are as wide as the type, which is what keeps the next global from
        // starting inside it.
        Init::External => Ok(Vec::new()),
        Init::Null | Init::Zero => Ok(vec![0u8; size as usize]),
        Init::Int(value, _) => {
            let mut out = vec![0u8; size.max(1) as usize];
            for i in 0..(size as usize).min(16) {
                out[i] = ((*value >> (8 * i)) & 0xff) as u8;
            }
            Ok(out)
        }
        Init::Str(bytes) => Ok(bytes.clone()),
        Init::Ptr(name) => {
            relas.push(Reloc { offset: base as u32, kind: RelocKind::Abs64, sym: name.clone(), addend: 0 });
            Ok(vec![0u8; 8])
        }
        Init::PtrList(names) => {
            let mut out = Vec::new();
            for (index, name) in names.iter().enumerate() {
                if name == "null" {
                    out.extend_from_slice(&0u64.to_le_bytes());
                } else {
                    relas.push(Reloc { offset: (base as usize + index * 8) as u32, kind: RelocKind::Abs64, sym: name.clone(), addend: 0 });
                    out.extend_from_slice(&0u64.to_le_bytes());
                }
            }
            Ok(out)
        }
        Init::Agg(members) => {
            let mut out = vec![0u8; size as usize];
            let mut offset = 0u64;
            for (member_ty, member) in members {
                let (member_size, member_align) = layouts.size_align(member_ty, &mut Vec::new());
                offset = align_up(offset, member_align.max(1));
                let bytes = init_bytes(member_ty, member, base + offset, relas, layouts)?;
                let end = (offset as usize).saturating_add(bytes.len()).min(out.len());
                if end > offset as usize {
                    out[offset as usize..end].copy_from_slice(&bytes[..end - offset as usize]);
                }
                offset += member_size;
            }
            Ok(out)
        }
        // A table of bytes is written as it was read: no member to place.
        Init::Bytes(bytes) => Ok(bytes.clone()),
        Init::Arr(elem, elements) => {
            let (element_size, _) = layouts.size_align(elem, &mut Vec::new());
            let mut out = Vec::new();
            for (index, element) in elements.iter().enumerate() {
                let bytes = init_bytes(elem, element, base + index as u64 * element_size, relas, layouts)?;
                out.extend_from_slice(&bytes);
            }
            Ok(out)
        }
    }
}
fn emit_global_init(g: &Global, layouts: &Layouts, relas_ro: &mut Vec<Reloc>, relas_data: &mut Vec<Reloc>, sec_idx: usize) -> Result<Vec<u8>, String> {
    let relas = if sec_idx == 1 { relas_ro } else { relas_data };
    let base = match sec_idx { 1 => { /* rodata current len unknown here - caller passes via offset calc: reloc offsets computed by caller? We need current buffer len. Workaround: caller appends after; we return bytes + relocs with placeholder offsets adjusted by caller via delta. Simpler: emit_global_init receives base from closure? See build_object: relas offsets set relative to this global start (0-based) and caller fixes by adding off. */ 0u32 }, _ => 0u32 };
    let _ = base;
    match &g.init {
        Init::External => Ok(Vec::new()),
        _ => init_bytes(&g.ty, &g.init, 0, relas, layouts),
    }
}

/// Whether the direct builder is consulted: `BUSTY_DIRECT=off` keeps every item
/// on the text path, which is the arm a measurement compares against.
fn direct_enabled() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var("BUSTY_DIRECT").as_deref() != Ok("off"))
}

impl Backend for NativeBackend {
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, String> {
        // A body this builder carries is assembled from its MIR: no IR text is
        // written for it and none is read back. Everything else takes the text
        // path below, whole.
        if direct_enabled() {
            if let Some(module) = direct::module_for_item(&item) {
                let bytes = build_object_for_module(module, self.shared)?;
                return Ok(Object { name: format!("{}.o", item.symbol), bytes });
            }
        }
        // Reuse LlvmBackend's tested module_text through the one shell
        // this backend built at construction, into its one reused buffer.
        self.shell.module_text_for_native_into(&item, &mut self.buf)?;
        let bytes = build_object_for_module(parse_module(&self.buf)?, self.shared)?;
        Ok(Object { name: format!("{}.o", item.symbol), bytes })
    }
    fn name(&self) -> &'static str { "native" }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn link_and_run(obj_bytes: &[u8], exe: &str) -> (i32, String) {
        let dir = std::env::temp_dir().join(format!("busty-native-test-{}-{}", std::process::id(), exe));
        std::fs::create_dir_all(&dir).unwrap();
        let obj = dir.join("prog.o"); let out = dir.join(exe);
        std::fs::write(&obj, obj_bytes).unwrap();
        let st = std::process::Command::new("cc").arg(&obj).arg("-o").arg(&out).arg("-lm").status().unwrap();
        assert!(st.success(), "cc link failed");
        let r = std::process::Command::new(&out).output().unwrap();
        (r.status.code().unwrap_or(-1), String::from_utf8_lossy(&r.stdout).to_string())
    }
    fn compile_ir(text: &str) -> Vec<u8> { build_object(text).expect("build_object") }

    #[test]
    fn hello_runs() {
        let ir = r#"
declare i64 @write(i32, ptr, i64)
@.str.0 = private unnamed_addr constant [14 x i8] c"hello, world\0A\00"
define i32 @main() {
entry:
  %w = call i64 @write(i32 1, ptr @.str.0, i64 13)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "hello");
        assert_eq!(code, 0); assert_eq!(out, "hello, world\n");
    }
    #[test]
    fn arithmetic_and_branch() {
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [4 x i8] c"%d\0A\00"
define i32 @main() {
entry:
  %a = add i64 20, 22
  %b = icmp eq i64 %a, 42
  br i1 %b, label %yes, label %no
yes:
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %a)
  ret i32 0
no:
  ret i32 1
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "arith");
        assert_eq!((code, out.as_str()), (0, "42\n"));
    }
    #[test]
    fn struct_and_call() {
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [4 x i8] c"%d\0A\00"
%S = type { i64, i64 }
define i64 @add2({ i64, i64 } %s) {
entry:
  %x = extractvalue { i64, i64 } %s, 0
  %y = extractvalue { i64, i64 } %s, 1
  %r = add i64 %x, %y
  ret i64 %r
}
define i32 @main() {
entry:
  %s = insertvalue { i64, i64 } undef, i64 19, 0
  %s2 = insertvalue { i64, i64 } %s, i64 23, 1
  %r = call i64 @add2({ i64, i64 } %s2)
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %r)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "structcall");
        assert_eq!((code, out.as_str()), (0, "42\n"));
    }
    #[test]
    fn unwind_style_phi() {
        // minimal loop with phi: sum 1..=5 via head phi
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [4 x i8] c"%d\0A\00"
define i32 @main() {
entry:
  br label %head
head:
  %i = phi i64 [ 1, %entry ], [ %inext, %body ]
  %acc = phi i64 [ 0, %entry ], [ %accnext, %body ]
  %done = icmp ugt i64 %i, 5
  br i1 %done, label %exit, label %body
body:
  %accnext = add i64 %acc, %i
  %inext = add i64 %i, 1
  br label %head
exit:
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %acc)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "philoop");
        assert_eq!((code, out.as_str()), (0, "15\n"));
    }
    #[test]
    fn x64_encodings() {
        let mut a = x64::Asm::new();
        a.push_r(x64::RBP); a.mov_r64_r64(x64::RBP, x64::RSP);
        assert_eq!(&a.code[..a.code.len()], &[0x55, 0x48, 0x89, 0xE5]);
        let mut b = x64::Asm::new(); b.mov_r64_imm64(x64::R8, 0x1122334455667788);
        assert_eq!(&b.code[..2], &[0x49, 0xB8]);
    }
    #[test]
    fn large_frame_is_probed_page_by_page() {
        // Above one page the prologue touches every 4 KiB page it allocates:
        // `sub rsp, 4096; test dword ptr [rsp], 0` repeated, remainder last.
        let mut a = x64::Asm::new();
        a.emit_probe_sub_rsp(9000);
        let sub4096: &[u8] = &[0x48, 0x81, 0xEC, 0x00, 0x10, 0x00, 0x00];
        let test_rsp: &[u8] = &[0xF7, 0x04, 0x24, 0x00, 0x00, 0x00, 0x00];
        let count = |pat: &[u8]| a.code.windows(pat.len()).filter(|w| *w == pat).count();
        assert_eq!(count(sub4096), 2);
        assert_eq!(count(test_rsp), 2);
        // 9000 = 4096 + 4096 + 808: the remainder is a plain sub, unprobed.
        assert!(a.code.windows(7).any(|w| w == [0x48, 0x81, 0xEC, 0x28, 0x03, 0x00, 0x00]), "{:02x?}", a.code);
        // Below one page there is nothing to grow through: a plain sub.
        let mut b = x64::Asm::new();
        b.emit_probe_sub_rsp(4095);
        assert_eq!(b.code.windows(2).filter(|w| *w == test_rsp).count(), 0);
        assert!(b.code.starts_with(&[0x48, 0x81, 0xEC]), "{:02x?}", b.code);
    }
    #[test]
    fn two_large_arrays_run_on_a_default_stack() {
        // Two 80 KiB locals once segfaulted: every temp-pool slot was laid
        // out at the widest aggregate (80 KiB) and the resulting ~8.6 MiB
        // frame exceeded the default 8 MiB stack. The frame now holds the
        // two arrays, their wide temps, and small slots for the rest.
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [6 x i8] c"%d %d\0A\00"
define i32 @main() {
entry:
  %a = alloca [10000 x i64]
  %b = alloca [10000 x i64]
  %z1 = insertvalue [10000 x i64] undef, i64 0, 0
  store [10000 x i64] %z1, ptr %a
  %z2 = insertvalue [10000 x i64] undef, i64 0, 0
  store [10000 x i64] %z2, ptr %b
  %pa = getelementptr inbounds [10000 x i64], ptr %a, i64 0, i64 9999
  store i64 1, ptr %pa
  %pb = getelementptr inbounds [10000 x i64], ptr %b, i64 0, i64 9999
  store i64 2, ptr %pb
  %va = load i64, ptr %pa
  %vb = load i64, ptr %pb
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %va, i64 %vb)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "twoarrays");
        assert_eq!((code, out.as_str()), (0, "1 2\n"));
    }
    #[test]
    fn ar_roundtrip() {
        let obj = compile_ir("define i32 @main() { entry: ret i32 0 }");
        let syms = ar::symbols_of(&obj);
        assert!(syms.iter().any(|s| s == "main"), "{syms:?}");
        let members = vec![ar::Member { name: "main.o".into(), data: obj.clone(), mtime: 0 }];
        let idx: Vec<(String, usize)> = syms.iter().map(|s| (s.clone(), 0)).collect();
        let arch = ar::build_archive(&members, &idx);
        assert!(arch.starts_with(b"!<arch>\n"));
        // GNU ar must read it back
        let dir = std::env::temp_dir().join(format!("busty-ar-test-{}-{}", std::process::id(), "main"));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("libt.a"); std::fs::write(&p, &arch).unwrap();
        let out = std::process::Command::new("ar").arg("t").arg(&p).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("main.o"), "{:?}", String::from_utf8_lossy(&out.stdout));
        let out2 = std::process::Command::new("nm").arg(&p).output().unwrap();
        assert!(String::from_utf8_lossy(&out2.stdout).contains("main"));
    }
    #[test]
    fn ar_streaming_matches_in_memory() {
        // The disk-to-disk writer must produce byte-for-byte the archive the
        // in-memory builder produces, for short and long member names alike:
        // the streaming offsets are computed from metadata, not payloads.
        let obj = compile_ir("define i32 @main() { entry: ret i32 0 }");
        let obj2 = compile_ir("define i32 @second_function() { entry: ret i32 7 }");
        let syms1 = ar::symbols_of(&obj);
        let syms2 = ar::symbols_of(&obj2);
        let dir = std::env::temp_dir().join(format!("busty-ar-stream-{}-{}", std::process::id(), "x"));
        std::fs::create_dir_all(&dir).unwrap();
        let f1 = dir.join("main.o"); let f2 = dir.join("a_very_long_member_name_here.o");
        std::fs::write(&f1, &obj).unwrap();
        std::fs::write(&f2, &obj2).unwrap();
        let members = vec![
            ar::Member { name: "main.o".into(), data: obj.clone(), mtime: 0 },
            ar::Member { name: "a_very_long_member_name_here.o".into(), data: obj2.clone(), mtime: 0 },
        ];
        let mut idx: Vec<(String, usize)> = Vec::new();
        for s in &syms1 { idx.push((s.clone(), 0)); }
        for s in &syms2 { idx.push((s.clone(), 1)); }
        let expected = ar::build_archive(&members, &idx);
        let slot2 = format!("{}/{}", dir.display(), "a_very_long_member_name_here.o");
        let mrefs = vec![
            ar::MemberRef { name: "main.o", path: Some(f1.to_str().unwrap()), bytes: &[], mtime: 0 },
            ar::MemberRef { name: "a_very_long_member_name_here.o", path: Some(slot2.as_str()), bytes: &[], mtime: 0 },
        ];
        let out_path = dir.join("libstream.a");
        ar::archive_files_to(&out_path, &mrefs).unwrap();
        let got = std::fs::read(&out_path).unwrap();
        assert_eq!(got, expected, "streaming archive differs from in-memory archive");
        // ...and GNU ar still reads the streamed form back.
        let out = std::process::Command::new("ar").arg("t").arg(&out_path).output().unwrap();
        let listing = String::from_utf8_lossy(&out.stdout);
        assert!(listing.contains("main.o") && listing.contains("a_very_long_member_name_here.o"), "{listing}");
    }
    #[test]
    fn ar_pack_matches_in_memory() {
        // The pack finish must produce byte-for-byte the in-memory archive:
        // short names (no strtab) and long names (strtab), odd and even sizes.
        let obj = compile_ir("define i32 @main() { entry: ret i32 0 }");
        let obj2 = compile_ir("define i32 @second_function() { entry: ret i32 7 }");
        let dir = std::env::temp_dir().join(format!("busty-ar-pack-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (names, datas) in [
            (vec!["main.o", "second.o"], vec![obj.clone(), obj2.clone()]),
            (vec!["main.o", "a_very_long_member_name_here.o"], vec![obj.clone(), obj2.clone()]),
        ] {
            let mut members: Vec<ar::Member> = Vec::new();
            let mut idx: Vec<(String, usize)> = Vec::new();
            let mut pack = ar::PackWriter::create_in(&dir, "packtest").unwrap();
            for (i, (name, data)) in names.iter().zip(&datas).enumerate() {
                let syms = ar::symbols_of(data);
                for s in &syms { idx.push((s.clone(), i)); }
                pack.append(name, data).unwrap();
                members.push(ar::Member { name: (*name).into(), data: data.clone(), mtime: 0 });
            }
            assert_eq!(pack.member_count(), members.len());
            let out_path = dir.join("libpack.a");
            pack.finish_into(&out_path).unwrap();
            let got = std::fs::read(&out_path).unwrap();
            let expected = ar::build_archive(&members, &idx);
            assert_eq!(got, expected, "pack archive differs for {names:?}");
        }
        // An empty pack is the empty archive: magic only.
        let pack = ar::PackWriter::create_in(&dir, "packtest").unwrap();
        let out_path = dir.join("libempty.a");
        let pack_path = pack.path().to_path_buf();
        pack.finish_into(&out_path).unwrap();
        assert_eq!(std::fs::read(&out_path).unwrap(), b"!<arch>\n");
        assert!(!pack_path.exists(), "pack file removed after finish");
        assert_eq!(pack_temp_files(&dir).len(), 0, "neither does the record stream it appended to the pack");
    }

    /// Every scratch file a pack writes, by name: the pack itself and the record
    /// stream beside it. A build that leaves one behind leaves a `.tmp` in the
    /// caller's out-dir.
    fn pack_temp_files(dir: &std::path::Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| entry.file_name().to_string_lossy().into_owned())
                    .filter(|name| name.contains(".busty-pack-"))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// A pack that is dropped without finishing — a build that failed after the
    /// item pass — takes the record stream with it, so nothing of the run
    /// survives in the out-dir.
    #[test]
    fn a_discarded_pack_leaves_no_temp_files() {
        let obj = compile_ir("define i32 @main() { entry: ret i32 0 }");
        let dir = std::env::temp_dir().join(format!("busty-ar-pack-discard-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut pack = ar::PackWriter::create_in(&dir, "discardtest").unwrap();
        pack.append("main.o", &obj).unwrap();
        assert_eq!(pack_temp_files(&dir).len(), 2, "the pack and its record stream exist while the pass runs");
        pack.discard();
        assert_eq!(pack_temp_files(&dir).len(), 0, "and both are gone after a discard");
    }
    #[test]
    fn small_adt_in_field_keeps_its_bytes() {
        // A struct of eight bytes or less is a value, not a pointer: the bytes of
        // its fields are what a read of the containing struct must find.
        let ir = r#"
%adt109 = type { i8, i32 }
%adt484 = type { i32, {}, %adt109 }
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [10 x i8] c"%d %d %d\0A\00"
define i32 @main() {
entry:
  %e = alloca %adt109
  %r = alloca %adt484
  %x = insertvalue %adt109 undef, i8 2, 0
  %y = insertvalue %adt109 %x, i32 17, 1
  store %adt109 %y, ptr %e
  %m = load %adt109, ptr %e
  %t = insertvalue %adt484 undef, i32 1, 0
  %s = insertvalue %adt484 %t, %adt109 %m, 2
  store %adt484 %s, ptr %r
  %g = getelementptr inbounds %adt484, ptr %r, i32 0, i32 2
  %v = load %adt109, ptr %g
  %kind = extractvalue %adt109 %v, 0
  %raw = extractvalue %adt109 %v, 1
  %k32 = zext i8 %kind to i32
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i32 %k32, i32 %raw, i32 3)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "smalladt");
        assert_eq!((code, out.as_str()), (0, "2 17 3\n"));
    }

    #[test]
    fn extractvalue_of_a_literal() {
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [4 x i8] c"%s\0A\00"
@s = private unnamed_addr constant [6 x i8] c"hello\00"
define i32 @main() {
entry:
  %p = extractvalue { ptr, i64 } { ptr @s, i64 5 }, 0
  %c = call i32 (ptr, ...) @printf(ptr @.fmt, ptr %p)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "litfield");
        assert_eq!((code, out.as_str()), (0, "hello\n"));
    }



    #[test]
    fn wide_integer_argument_and_division() {
        // A 128-bit constant is passed to a callee as sixteen bytes, and the
        // division it takes is libgcc's `__udivti3` with both halves in place.
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [6 x i8] c"%lx %lx\0A\00"
define internal i64 @half(i128 %v) {
entry:
  %q = udiv i128 %v, 10
  %lo = trunc i128 %q to i64
  ret i64 %lo
}
define i32 @main() {
entry:
  %r = call i64 @half(i128 100)
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %r, i64 0)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "probe128");
        assert_eq!((code, out.as_str()), (0, "a 0\n"));
    }


    #[test]
    fn wide_integer_loop_exit() {
        // A sixteen-byte phi carried round a loop, and the equality that ends it:
        // the two words of a 128-bit value are compared as one number.
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [10 x i8] c"%ld %ld\0A\00"
define i32 @main() {
entry:
  br label %head
head:
  %v1 = phi i128 [ 100, %entry ], [ %q, %head ]
  %q = udiv i128 %v1, 10
  %zero = icmp eq i128 %q, 0
  br i1 %zero, label %done, label %head
done:
  %lo = trunc i128 %v1 to i64
  %loq = trunc i128 %q to i64
  %p = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %lo, i64 %loq)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "probe128loop");
        assert_eq!((code, out.as_str()), (0, "1 0\n"));
    }


    #[test]
    fn aggregate_return_writes_through_the_return_pointer() {
        // A struct return copies into the caller's buffer: materializing the
        // value must not leave the return pointer pointing at the temporary.
        let ir = r#"
declare i32 @printf(ptr, ...)
@.fmt = private unnamed_addr constant [4 x i8] c"%.*s\0A\00"
@s = private unnamed_addr constant [5 x i8] c"wide\00"
define { ptr, i64 } @mk() {
entry:
  ret { ptr, i64 } { ptr @s, i64 4 }
}
define i32 @main() {
entry:
  %v = call { ptr, i64 } @mk()
  %p = extractvalue { ptr, i64 } %v, 0
  %n = extractvalue { ptr, i64 } %v, 1
  %c = call i32 (ptr, ...) @printf(ptr @.fmt, i64 %n, ptr %p)
  ret i32 0
}
"#;
        let (code, out) = link_and_run(&compile_ir(ir), "proberet");
        assert_eq!((code, out.as_str()), (0, "wide\n"));
    }

    #[test]
    fn elf_is_et_rel() {
        let obj = compile_ir("define i32 @main() { entry: ret i32 0 }");
        assert_eq!(&obj[0..4], b"\x7fELF");
        assert_eq!(u16::from_le_bytes([obj[16], obj[17]]), 1);
    }
    #[test]
    fn weak_globals_dedup() {
        let ir = r#"
@busty_unwind_top = linkonce_odr global ptr null
@busty_unwinding = linkonce_odr global i8 0
define linkonce_odr void @busty_unwind() {
entry:
  ret void
}
"#;
        let a = compile_ir(ir); let b = compile_ir(ir);
        let dir = std::env::temp_dir().join(format!("busty-native-weak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.o"), &a).unwrap(); std::fs::write(dir.join("b.o"), &b).unwrap();
        let st = std::process::Command::new("cc").arg("-shared").arg(dir.join("a.o")).arg(dir.join("b.o")).arg("-o").arg(dir.join("w.so")).status().unwrap();
        assert!(st.success(), "weak dedup link");
    }

    /// A module built without text at all lowers to the object the text reader
    /// gives. This is the read side's whole contract — the tables, the blocks and
    /// the instructions are enough — and it is what a direct emitter hands over.
    #[test]
    fn a_module_built_without_text_lowers_to_the_same_object() {
        let built = Module {
            named: FxHashMap::default(),
            globals: Vec::new(),
            declares: Vec::new(),
            defines: vec![Define {
                linkage: String::new(),
                ret: Ty::I32,
                name: "ret42".to_string(),
                params: Vec::new(),
                blocks: vec![Block {
                    label: "entry".to_string(),
                    instrs: vec![Instr::Ret { ty: Ty::I32, val: Some(Operand::Int(42)) }],
                }],
            }],
        };
        let text = "define i32 @ret42() {\nentry:\n  ret i32 42\n}\n";
        assert_eq!(
            build_object_from_module(built).expect("the module lowers"),
            build_object(text).expect("the text lowers")
        );
    }

    /// The width check reads the module rather than the text it was written as, so
    /// a module that never had text is still held to the width of what it stores
    /// through — the check is not lost to the direct path.
    #[test]
    fn a_module_built_without_text_is_still_width_checked() {
        let built = Module {
            named: FxHashMap::default(),
            globals: Vec::new(),
            declares: Vec::new(),
            defines: vec![Define {
                linkage: String::new(),
                ret: Ty::Void,
                name: "f".to_string(),
                params: Vec::new(),
                blocks: vec![Block {
                    label: "entry".to_string(),
                    instrs: vec![
                        Instr::Alloca { dest: "a".to_string(), ty: Ty::I32 },
                        Instr::Store { ty: Ty::I64, val: Operand::Int(7), dst: Operand::Var("a".to_string()), atomic: false },
                        Instr::Ret { ty: Ty::Void, val: None },
                    ],
                }],
            }],
        };
        let error = build_object_from_module(built).expect_err("an eight-byte store into four bytes must be refused");
        assert!(error.contains("8 bytes into a 4-byte destination (%a)"), "{error}");
        assert!(error.contains("i64"), "{error}");
    }
}
