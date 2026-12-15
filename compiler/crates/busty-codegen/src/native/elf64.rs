//! Minimal Linux x86-64 ET_REL ELF64 emitter.
use super::lower::FxHashMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RelocKind {
    Plt32,
    Pc32,
    Abs64,
    /// `R_X86_64_REX_GOTPCRELX`: the disp32 is an offset to an entry of the global
    /// offset table that holds the symbol's address. A shared object reaches a
    /// symbol it does not define through the GOT and not by a PC-relative
    /// reference, because the loader may place it anywhere: `ld` refuses a
    /// `PC32` against a symbol that is not bound in the same object, and the
    /// relaxed form (`41`) lets the linker turn the load back into an `lea` when
    /// the symbol turns out to be local after all.
    GotPcRel,
}
impl RelocKind {
    pub fn code(&self) -> u32 {
        match self { RelocKind::Plt32 => 4, RelocKind::Pc32 => 2, RelocKind::Abs64 => 1, RelocKind::GotPcRel => 41 }
    }
}
#[derive(Clone, Debug)]
pub struct Reloc { pub offset: u32, pub kind: RelocKind, pub sym: String, pub addend: i32 }
#[derive(Clone, Debug)]
pub struct Symbol { pub name: String, pub bind: u8, pub ty: u8, pub section: Option<usize>, pub value: u64, pub size: u64, pub weak: bool } // section index into sections list
#[derive(Clone, Debug)]
pub struct Section { pub name: String, pub ty: u32, pub flags: u64, pub data: Vec<u8>, pub entsize: u64, pub link: u32, pub info: u32, pub align: u64 }
pub const SHT_SYMTAB: u32 = 2; pub const SHT_STRTAB: u32 = 3; pub const SHT_RELA: u32 = 4; pub const SHT_NOBITS: u32 = 8; pub const SHT_PROGBITS: u32 = 1;
pub const SHF_WRITE: u64 = 1; pub const SHF_ALLOC: u64 = 2; pub const SHF_EXECINSTR: u64 = 4;
pub const STB_LOCAL: u8 = 0; pub const STB_GLOBAL: u8 = 1; pub const STB_WEAK: u8 = 2;
pub const STT_NOTYPE: u8 = 0; pub const STT_OBJECT: u8 = 1; pub const STT_FUNC: u8 = 2; pub const STT_SECTION: u8 = 3;

pub struct ElfBuilder {
    pub sections: Vec<Section>,
    pub symbols: Vec<Symbol>,
    pub text_relocs: Vec<Reloc>,
    pub rodata_relocs: Vec<Reloc>,
    pub data_relocs: Vec<Reloc>,
}
impl ElfBuilder {
    pub fn new() -> ElfBuilder { ElfBuilder { sections: Vec::new(), symbols: Vec::new(), text_relocs: Vec::new(), rodata_relocs: Vec::new(), data_relocs: Vec::new() } }
    pub fn add_section(&mut self, s: Section) -> usize { self.sections.push(s); self.sections.len() - 1 }
    pub fn find_section(&self, name: &str) -> Option<usize> { self.sections.iter().position(|s| s.name == name) }
    pub fn sym_index(&self, name: &str) -> Option<usize> { self.symbols.iter().position(|s| s.name == name) }
    pub fn ensure_sym(&mut self, name: &str, bind: u8, ty: u8, sec: Option<usize>, val: u64, size: u64) -> usize {
        if let Some(i) = self.symbols.iter().position(|s| s.name == name) { return i; }
        self.symbols.push(Symbol { name: name.to_string(), bind, ty, section: sec, value: val, size, weak: bind == STB_WEAK });
        self.symbols.len() - 1
    }
    pub fn build(mut self) -> Vec<u8> {
        // sections order: 0 null, then user sections (text, rodata, data, bss...), then
        // rela sections appended by caller beforehand? We append rela.text/rodata/data here if relocs nonempty.
        // Ensure symtab/strtab/shstrtab created after.
        let text_idx = self.find_section(".text");
        let rodata_idx = self.find_section(".rodata");
        let data_idx = self.find_section(".data");
        // Build rela section payloads now (need sym indices; symbols will be finalized below but
        // indices of locals must come first in symtab -- caller must ensure locals added first or
        // we sort: locals (incl section syms) first, then globals/weak, preserving relative order.
        let mut order: Vec<usize> = Vec::new();
        // null symbol implicit index0
        for (i, s) in self.symbols.iter().enumerate() { if s.bind != STB_GLOBAL && s.bind != STB_WEAK { order.push(i); } }
        let n_local = order.len();
        for (i, s) in self.symbols.iter().enumerate() { if s.bind == STB_GLOBAL || s.bind == STB_WEAK { order.push(i); } }
        // map old idx -> new: by position, what a scan would have found, keyed
        // once per object rather than re-scanned per relocation. A module with
        // one define and hundreds of relocations pays one table build, not
        // hundreds of walks over its symbols.
        let mut newidx: Vec<usize> = vec![0; self.symbols.len()];
        for (n, &o) in order.iter().enumerate() { newidx[o] = n + 1; }
        let mut by_name: FxHashMap<&str, u32> = FxHashMap::default();
        for (o, sym) in self.symbols.iter().enumerate() {
            by_name.entry(sym.name.as_str()).or_insert_with(|| newidx[o] as u32);
        }
        let sym_index_of = |name: &str| -> u32 { by_name.get(name).copied().unwrap_or(0) };
        let mk_rela = |relocs: &[Reloc]| -> Vec<u8> {
            let mut v = Vec::new();
            for r in relocs {
                v.extend_from_slice(&(r.offset as u64).to_le_bytes());
                let si = sym_index_of(&r.sym);
                let info = ((si as u64) << 32) | (r.kind.code() as u64);
                v.extend_from_slice(&info.to_le_bytes());
                v.extend_from_slice(&(r.addend as i64).to_le_bytes());
            }
            v
        };
        // append rela sections
        let mut rela_secs: Vec<(usize, Vec<u8>)> = Vec::new(); // (target section idx, payload)
        if !self.text_relocs.is_empty() { if let Some(t) = text_idx { rela_secs.push((t, mk_rela(&self.text_relocs))); } }
        if !self.rodata_relocs.is_empty() { if let Some(t) = rodata_idx { rela_secs.push((t, mk_rela(&self.rodata_relocs))); } }
        if !self.data_relocs.is_empty() { if let Some(t) = data_idx { rela_secs.push((t, mk_rela(&self.data_relocs))); } }
        // Build strtab. Symbols stay in `self.symbols`; the ordered view
        // and the offset table borrow their names instead of cloning
        // every symbol (name string included) per object.
        let mut strtab: Vec<u8> = vec![0];
        let mut str_off: FxHashMap<&str, u32> = FxHashMap::default();
        let null_sym = Symbol { name: String::new(), bind: 0, ty: 0, section: None, value: 0, size: 0, weak: false };
        let mut ordered_syms: Vec<&Symbol> = vec![&null_sym];
        for &o in &order { let s = &self.symbols[o]; if !s.name.is_empty() && !str_off.contains_key(s.name.as_str()) { str_off.insert(s.name.as_str(), strtab.len() as u32); strtab.extend_from_slice(s.name.as_bytes()); strtab.push(0); } ordered_syms.push(s); }
        // symtab
        let mut symtab: Vec<u8> = Vec::new();
        for (i, s) in ordered_syms.iter().enumerate() {
            let name_off = if s.name.is_empty() { 0 } else { *str_off.get(s.name.as_str()).unwrap_or(&0) };
            symtab.extend_from_slice(&(name_off as u32).to_le_bytes());
            symtab.push((s.bind << 4) | s.ty); symtab.push(0);
            let shndx: u16 = match s.section { Some(sec) => (sec + 1) as u16, None => 0 }; // +1 for null section at 0
            symtab.extend_from_slice(&shndx.to_le_bytes());
            symtab.extend_from_slice(&s.value.to_le_bytes());
            symtab.extend_from_slice(&s.size.to_le_bytes());
            let _ = i;
        }
        // Assemble final section list: [null] + users + relas + symtab + strtab + shstrtab + note
        // note.GNU-stack is added by caller as user section if desired; append here if missing? caller adds.
        let mut secs: Vec<Section> = Vec::new();
        secs.push(Section { name: String::new(), ty: 0, flags: 0, data: Vec::new(), entsize: 0, link: 0, info: 0, align: 0 });
        // Move the user sections (their data buffers included) instead
        // of cloning every section payload into the output list.
        for s in std::mem::take(&mut self.sections) { secs.push(s); }
        let symtab_idx = secs.len() + rela_secs.len();
        let strtab_idx = symtab_idx + 1;
        let shstrtab_idx = strtab_idx + 1;
        for (target, payload) in rela_secs {
            let tname = match target { t if Some(t) == text_idx => ".rela.text", t if Some(t) == rodata_idx => ".rela.rodata", t if Some(t) == data_idx => ".rela.data", _ => ".rela.text" };
            secs.push(Section { name: tname.to_string(), ty: SHT_RELA, flags: 0, data: payload, entsize: 24, link: symtab_idx as u32, info: (target + 1) as u32, align: 8 });
        }
        secs.push(Section { name: ".symtab".into(), ty: SHT_SYMTAB, flags: 0, data: symtab, entsize: 24, link: strtab_idx as u32, info: n_local as u32 + 1, align: 8 });
        secs.push(Section { name: ".strtab".into(), ty: SHT_STRTAB, flags: 0, data: strtab, entsize: 0, link: 0, info: 0, align: 1 });
        secs.push(Section { name: ".shstrtab".into(), ty: SHT_STRTAB, flags: 0, data: Vec::new(), entsize: 0, link: 0, info: 0, align: 1 }); // filled below
        // shstrtab content
        let mut shstr: Vec<u8> = vec![0];
        let mut sh_name_off: Vec<u32> = Vec::new();
        for s in secs.iter() {
            if s.name.is_empty() { sh_name_off.push(0); } else { sh_name_off.push(shstr.len() as u32); shstr.extend_from_slice(s.name.as_bytes()); shstr.push(0); }
        }
        secs[shstrtab_idx].data = shstr;
        // Layout: ehdr 64 bytes, then section contents aligned
        let ehdr_size = 64u64;
        let mut offs: Vec<u64> = Vec::new();
        let mut cur = ehdr_size;
        for s in secs.iter() {
            if s.ty == SHT_NOBITS { offs.push(cur); continue; }
            let al = s.align.max(1);
            cur = (cur + al - 1) / al * al;
            offs.push(cur);
            cur += s.data.len() as u64;
        }
        let shoff = { let al = 8u64; (cur + al - 1) / al * al };
        let shnum = secs.len() as u16;
        let shstrndx = shstrtab_idx as u16;
        let mut out: Vec<u8> = Vec::new();
        // e_ident
        out.extend_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        out.extend_from_slice(&1u16.to_le_bytes()); // ET_REL
        out.extend_from_slice(&62u16.to_le_bytes()); // EM_X86_64
        out.extend_from_slice(&1u32.to_le_bytes()); // version
        out.extend_from_slice(&0u64.to_le_bytes()); // entry
        out.extend_from_slice(&0u64.to_le_bytes()); // phoff
        out.extend_from_slice(&shoff.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes()); // flags
        out.extend_from_slice(&64u16.to_le_bytes()); // ehsize
        out.extend_from_slice(&0u16.to_le_bytes()); // phentsize
        out.extend_from_slice(&0u16.to_le_bytes()); // phnum
        out.extend_from_slice(&64u16.to_le_bytes()); // shentsize
        out.extend_from_slice(&shnum.to_le_bytes());
        out.extend_from_slice(&shstrndx.to_le_bytes());
        assert_eq!(out.len(), 64);
        for (i, s) in secs.iter().enumerate() {
            if s.ty == SHT_NOBITS { continue; }
            let want = offs[i] as usize;
            if out.len() < want { out.resize(want, 0); }
            out.extend_from_slice(&s.data);
        }
        if (out.len() as u64) < shoff { out.resize(shoff as usize, 0); }
        for (i, s) in secs.iter().enumerate() {
            out.extend_from_slice(&sh_name_off[i].to_le_bytes());
            out.extend_from_slice(&s.ty.to_le_bytes());
            out.extend_from_slice(&s.flags.to_le_bytes());
            out.extend_from_slice(&0u64.to_le_bytes()); // addr
            out.extend_from_slice(&offs[i].to_le_bytes());
            let sz = if s.ty == SHT_NOBITS { 0u64 } else { s.data.len() as u64 }; // bss size tracked via caller? use section.data len for nobits encoded in entsize? handled below
            out.extend_from_slice(&sz.to_le_bytes());
            out.extend_from_slice(&s.link.to_le_bytes());
            out.extend_from_slice(&s.info.to_le_bytes());
            let al = s.align.max(1);
            out.extend_from_slice(&al.to_le_bytes());
            out.extend_from_slice(&s.entsize.to_le_bytes());
        }
        // Fix nobits sizes: caller encodes desired bss size in Section.data.len()? For NOBITS we store size in align-independent field:
        // We used data empty; patch: if any nobits section, its size was stashed in entsize by lower (see build_object). Re-patch:
        // (handled by caller setting entsize=size for bss and our loop above wrote data.len()=0 -- patch now)
        for (i, s) in secs.iter().enumerate() {
            if s.ty == SHT_NOBITS {
                let base = shoff as usize + i * 64 + 32;
                out[base..base+8].copy_from_slice(&(s.entsize).to_le_bytes());
            }
        }
        out
    }
}
