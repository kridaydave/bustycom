//! Minimal x86-64 assembler: GP + SSE2, REX/ModRM/SIB, RIP-relative and
//! symbolic relocations. Streaming: bytes append to one reusable buffer.
use super::elf64::{Reloc, RelocKind};
use super::lower::FxHashMap;

pub const RAX: u32 = 0; pub const RCX: u32 = 1; pub const RDX: u32 = 2; pub const RBX: u32 = 3;
pub const RSP: u32 = 4; pub const RBP: u32 = 5; pub const RSI: u32 = 6; pub const RDI: u32 = 7;
pub const R8: u32 = 8; pub const R9: u32 = 9; pub const R10: u32 = 10; pub const R11: u32 = 11;
pub const R12: u32 = 12; pub const R13: u32 = 13; pub const R14: u32 = 14; pub const R15: u32 = 15;
// sub-register (low byte) aliases addressed via reg byte codes
pub const AL: u32 = 0; pub const CL: u32 = 1; pub const DL: u32 = 2; pub const BL: u32 = 3;
pub const SPL: u32 = 4; pub const BPL: u32 = 5; pub const SIL: u32 = 6; pub const DIL: u32 = 7;

#[derive(Default)]
pub struct Asm {
    pub code: Vec<u8>,
    pub relocs: Vec<Reloc>,
    pub labels: FxHashMap<String, u32>,
    pub fixups: Vec<Fixup>, // branches whose displacement lands at the end (internal)
    /// The shallowest `[rbp - d]` the temp pool occupies on this frame, when this
    /// pass lays one out. Every operand at or below it addresses the pool, and the
    /// pool is the only region whose layout a later pass can move — so each such
    /// disp32 field's position and value are kept, and `lower_define` rewrites them
    /// instead of lowering the body a second time.
    pub pool_top: Option<i32>,
    /// `(byte offset of the disp32 field, the value emitted into it)`.
    pub pool_fields: Vec<(u32, i32)>,
    /// Where the prologue stored the frame size, when it stored it as one imm32
    /// (`sub rsp, imm32`): the one other field a re-laid-out pool moves.
    pub frame_imm: Option<u32>,
}
#[derive(Clone, PartialEq, Debug)]
/// One branch whose relative displacement is not known until its label lands.
pub struct Fixup {
    /// Offset in `code` of the displacement field.
    pub at: u32,
    /// Bytes the field occupies: 4 for `jmp`/`jcc`/`call`, 1 for `jmp8`.
    pub width: u8,
    /// The label the displacement is relative to.
    pub label: String,
}
#[derive(Clone, PartialEq)]
pub enum Mem { Base(u32), Rip, BaseIdxDisp(u32, u32, i32), BaseDisp(u32, i32), RipDisp(i32), Sym(String, RelocKind, i32) }
pub fn mem_sym(name: &str, kind: RelocKind, add: i32) -> Mem { Mem::Sym(name.to_string(), kind, add) }

impl Asm {
    pub fn new() -> Asm { Asm::default() }
    pub fn clear(&mut self) {
        self.code.clear(); self.relocs.clear(); self.labels.clear(); self.fixups.clear();
        self.pool_top = None; self.pool_fields.clear(); self.frame_imm = None;
    }
    /// Record a disp32 field that addresses the pool, if this operand is one.
    fn note_pool(&mut self, base: u32, pos: u32, d: i32) {
        if base != RBP { return; }
        if let Some(top) = self.pool_top {
            if d <= top { self.pool_fields.push((pos, d)); }
        }
    }
    pub fn here(&self) -> u32 { self.code.len() as u32 }
    pub fn label(&mut self, name: &str) { self.labels.insert(name.to_string(), self.here()); }
    fn b(&mut self, x: u8) { self.code.push(x); }
    fn rex(&mut self, w: bool, r: bool, x: bool, bb: bool) { self.rex_opt(w, r, x, bb, false); }
    /// A REX prefix is implied by its extension bits, except on an 8-bit operand:
    /// `spl`, `bpl`, `sil` and `dil` are register numbers 4..7 that exist only
    /// under a prefix, and without one those numbers mean the legacy high bytes
    /// `ah`/`ch`/`dh`/`bh`. `force` writes a bare 0x40 for them.
    fn rex_opt(&mut self, w: bool, r: bool, x: bool, bb: bool, force: bool) {
        let mut v = 0x40u8;
        if w { v |= 8; } if r { v |= 4; } if x { v |= 2; } if bb { v |= 1; }
        if v != 0x40 || force { self.b(v); }
    }
    fn byte_needs_rex(reg: u32) -> bool { (reg & 7) >= 4 }
    fn reg_reg(&mut self, reg: u32, rm: u32) { self.b(0xC0 | (((reg & 7) as u8) << 3) | (rm as u8 & 7)); }
    pub fn emit_reloc32(&mut self, name: &str, kind: RelocKind, add: i32) {
        let eff_add = match kind { RelocKind::Pc32 | RelocKind::Plt32 | RelocKind::GotPcRel => add - 4, RelocKind::Abs64 => add };
        let off = self.here();
        self.code.extend_from_slice(&eff_add.to_le_bytes());
        self.relocs.push(Reloc { offset: off, kind, sym: name.to_string(), addend: eff_add });
    }

    // simpler explicit helpers (avoid generic mem confusion) -----------------
    pub fn mov_r64_r64(&mut self, dst: u32, src: u32) { self.rex(true, (src>>3)&1==1, false, (dst>>3)&1==1); self.b(0x89); self.modrm_reg(src, dst); }
    pub fn mov_r64_imm32(&mut self, dst: u32, v: i32) { self.rex(true, false, false, (dst>>3)&1==1); self.b(0xC7); self.reg_reg(0, dst); self.code.extend_from_slice(&v.to_le_bytes()); }
    pub fn mov_r32_imm32(&mut self, dst: u32, v: i32) { self.rex(false, false, false, (dst>>3)&1==1); self.b(0xC7); self.reg_reg(0, dst); self.code.extend_from_slice(&v.to_le_bytes()); }
    pub fn mov_r64_imm64(&mut self, dst: u32, v: u64) { self.rex(true, false, false, (dst>>3)&1==1); self.b(0xB8 | (dst as u8 & 7)); self.code.extend_from_slice(&v.to_le_bytes()); }
    fn modrm_reg(&mut self, reg: u32, rm: u32) { self.b(0xC0 | (((reg & 7) as u8) << 3) | (rm as u8 & 7)); }
    pub fn mov_r64_mem(&mut self, dst: u32, m: Mem) { self.op_rm(&[], 0x8B, true, dst, m); }
    pub fn mov_mem_r64(&mut self, m: Mem, src: u32) { self.op_rm(&[], 0x89, true, src, m); }
    pub fn mov_r32_mem(&mut self, dst: u32, m: Mem) { self.op_rm(&[], 0x8B, false, dst, m); }
    pub fn mov_mem_r32(&mut self, m: Mem, src: u32) { self.op_rm(&[], 0x89, false, src, m); }
    pub fn mov_r8_mem(&mut self, dst: u32, m: Mem) { self.op_rm_b(&[], 0x8A, false, dst, m, true); }
    pub fn mov_mem_r8(&mut self, m: Mem, src: u32) { self.op_rm_b(&[], 0x88, false, src, m, true); }
    pub fn mov_r16_mem(&mut self, dst: u32, m: Mem) { self.op_rm(&[0x66], 0x8B, false, dst, m); }
    pub fn mov_mem_r16(&mut self, m: Mem, src: u32) { self.op_rm(&[0x66], 0x89, false, src, m); }
    fn needs_sib(b: u32) -> bool { (b & 7) == 4 }
    fn op_rm(&mut self, prefix: &[u8], op: u8, w: bool, reg: u32, m: Mem) { self.op_rm_b(prefix, op, w, reg, m, false); }
    /// `byte`: the opcode addresses an 8-bit operand, so a register in the ModRM
    /// reg field numbered 4..7 is `spl`/`bpl`/`sil`/`dil` and needs a REX prefix.
    fn op_rm_b(&mut self, prefix: &[u8], op: u8, w: bool, reg: u32, m: Mem, byte: bool) {
        for p in prefix { self.b(*p); }
        let force = byte && Self::byte_needs_rex(reg);
        match m {
            Mem::Base(b) => {
                let rex_b = ((b>>3)&1)==1; let rex_r = ((reg>>3)&1)==1;
                if (b&7)==5 { // rbp/r13: need disp8 0
                    self.rex_opt(w, rex_r, false, rex_b, force); self.b(op);
                    self.b((1<<6)|(((reg&7) as u8)<<3)|5); self.b(0);
                } else if Self::needs_sib(b) {
                    self.rex_opt(w, rex_r, false, rex_b, force); self.b(op);
                    self.b(((reg&7) as u8)<<3 | 4); self.b(0x24);
                } else { self.rex_opt(w, rex_r, false, rex_b, force); self.b(op); self.b(((reg&7) as u8)<<3 | (b as u8&7)); }
            }
            Mem::BaseDisp(b, d) => {
                let rex_b=((b>>3)&1)==1; let rex_r=((reg>>3)&1)==1;
                self.rex_opt(w, rex_r, false, rex_b, force); self.b(op);
                if d>=-128 && d<=127 {
                    self.b((1<<6)|(((reg&7) as u8)<<3)|(b as u8&7));
                    if Self::needs_sib(b) { self.b(0x24); }
                    self.b(d as u8);
                } else {
                    self.b((2<<6)|(((reg&7) as u8)<<3)|(b as u8&7));
                    if Self::needs_sib(b) { self.b(0x24); }
                    let pos = self.here();
                    self.code.extend_from_slice(&d.to_le_bytes());
                    self.note_pool(b, pos, d);
                }
            }
            Mem::BaseIdxDisp(b, ix, d) => {
                let rex_b=((b>>3)&1)==1; let rex_r=((reg>>3)&1)==1; let rex_x=((ix>>3)&1)==1;
                self.rex_opt(w, rex_r, rex_x, rex_b, force); self.b(op);
                self.b((2<<6)|(((reg&7) as u8)<<3)|4);
                self.b((((ix&7) as u8)<<3)|(b as u8&7));
                self.code.extend_from_slice(&d.to_le_bytes());
            }
            Mem::Rip => { self.rex_opt(w, ((reg>>3)&1)==1, false, false, force); self.b(op); self.b(((reg&7) as u8)<<3|5); self.code.extend_from_slice(&0i32.to_le_bytes()); }
            Mem::RipDisp(d) => { self.rex_opt(w, ((reg>>3)&1)==1, false, false, force); self.b(op); self.b(((reg&7) as u8)<<3|5); self.code.extend_from_slice(&d.to_le_bytes()); }
            Mem::Sym(n,k,a) => { self.rex_opt(w, ((reg>>3)&1)==1, false, false, force); self.b(op); self.b(((reg&7) as u8)<<3|5); self.emit_reloc32(&n,k,a); }
        }
    }
    // ALU reg,reg : op in {add 01, or 09, adc 11, sbb 19, and 21, sub 29, xor 31, cmp 39}
    // The ALU opcode byte's low bit is the operand width: 0x00/0x08/…/0x38 are the
    // r/m8,r8 forms, 0x01/0x09/…/0x39 the 16/32/64-bit ones.
    fn alu_byte_op(op: u8) -> bool { op & 1 == 0 }
    pub fn alu_rr(&mut self, op: u8, w: bool, dst: u32, src: u32) {
        let force = Self::alu_byte_op(op) && (Self::byte_needs_rex(src) || Self::byte_needs_rex(dst));
        self.rex_opt(w, (src>>3)&1==1, false, (dst>>3)&1==1, force); self.b(op); self.modrm_reg(src, dst);
    }
    pub fn alu_rm(&mut self, op: u8, w: bool, reg: u32, m: Mem) { self.op_rm_b(&[], op, w, reg, m, Self::alu_byte_op(op)); }
    pub fn add_r64_r64(&mut self,d:u32,s:u32){self.alu_rr(0x01,true,d,s);}
    pub fn and_r64_r64(&mut self,d:u32,s:u32){self.alu_rr(0x21,true,d,s);}
    pub fn sub_r64_r64(&mut self,d:u32,s:u32){self.alu_rr(0x29,true,d,s);}
    pub fn cmp_r64_r64(&mut self,a:u32,b_:u32){self.alu_rr(0x39,true,a,b_);}
    pub fn test_r64_r64(&mut self,a:u32,b_:u32){self.rex(true,(b_>>3)&1==1,false,(a>>3)&1==1);self.b(0x85);self.modrm_reg(b_,a);}
    pub fn imul_r64_r64(&mut self,d:u32,s:u32){self.rex(true,(d>>3)&1==1,false,(s>>3)&1==1);self.b(0x0F);self.b(0xAF);self.modrm_reg(d,s);}
    pub fn imul_r32_r32(&mut self,d:u32,s:u32){self.rex(false,(d>>3)&1==1,false,(s>>3)&1==1);self.b(0x0F);self.b(0xAF);self.modrm_reg(d,s);}
    pub fn shl_cl(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xD3);self.reg_reg(4,d);}
    pub fn shr_cl(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xD3);self.reg_reg(5,d);}
    pub fn sar_cl(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xD3);self.reg_reg(7,d);}
    pub fn shl8_cl(&mut self,d:u32){self.rex_opt(false,false,false,(d>>3)&1==1,Self::byte_needs_rex(d));self.b(0xD2);self.reg_reg(4,d);}
    pub fn shr8_cl(&mut self,d:u32){self.rex_opt(false,false,false,(d>>3)&1==1,Self::byte_needs_rex(d));self.b(0xD2);self.reg_reg(5,d);}
    pub fn sar8_cl(&mut self,d:u32){self.rex_opt(false,false,false,(d>>3)&1==1,Self::byte_needs_rex(d));self.b(0xD2);self.reg_reg(7,d);}
    pub fn rol_cl(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xD3);self.reg_reg(0,d);}
    pub fn ror_cl(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xD3);self.reg_reg(1,d);}
    pub fn not_r64(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xF7);self.reg_reg(2,d);}
    pub fn neg_r64(&mut self,d:u32){self.rex(true,false,false,(d>>3)&1==1);self.b(0xF7);self.reg_reg(3,d);}
    pub fn neg_r32(&mut self,d:u32){self.rex(false,false,false,(d>>3)&1==1);self.b(0xF7);self.reg_reg(3,d);}
    pub fn neg_r8(&mut self,d:u32){self.rex_opt(false,false,false,(d>>3)&1==1,Self::byte_needs_rex(d));self.b(0xF6);self.reg_reg(3,d);}
    pub fn push_r(&mut self,d:u32){ if ((d>>3)&1)==1 {self.b(0x41);} self.b(0x50|(d as u8&7)); }
    pub fn pop_r(&mut self,d:u32){ if ((d>>3)&1)==1 {self.b(0x41);} self.b(0x58|(d as u8&7)); }
    pub fn lea_r64_mem(&mut self,d:u32,m:Mem){self.op_rm(&[],0x8D,true,d,m);}
    pub fn lea_r64_label(&mut self,d:u32,l:&str){ self.rex(true,((d>>3)&1)==1,false,false); self.b(0x8D); self.b((((d&7) as u8)<<3)|5); let off=self.here(); self.code.extend_from_slice(&0i32.to_le_bytes()); self.fixups.push(Fixup{at:off,width:4,label:l.to_string()}); }
    pub fn jmp_label(&mut self,l:&str){ self.b(0xE9); let off=self.here(); self.code.extend_from_slice(&0i32.to_le_bytes()); self.fixups.push(Fixup{at:off,width:4,label:l.to_string()}); }
    pub fn jcc_label(&mut self,cc:u8,l:&str){ self.b(0x0F); self.b(0x80|cc); let off=self.here(); self.code.extend_from_slice(&0i32.to_le_bytes()); self.fixups.push(Fixup{at:off,width:4,label:l.to_string()}); }
    pub fn jmp8(&mut self,l:&str){ self.b(0xEB); let off=self.here(); self.code.push(0); self.fixups.push(Fixup{at:off,width:1,label:l.to_string()}); }
    pub fn call_label(&mut self,l:&str){ self.b(0xE8); let off=self.here(); self.code.extend_from_slice(&0i32.to_le_bytes()); self.fixups.push(Fixup{at:off,width:4,label:l.to_string()}); }
    pub fn call_sym(&mut self,name:&str){ self.b(0xE8); self.emit_reloc32(name,RelocKind::Plt32,0); }
    pub fn call_reg(&mut self,r:u32){ self.rex(false,false,false,(r>>3)&1==1); self.b(0xFF); self.reg_reg(2,r); }
    pub fn lea_sym(&mut self,d:u32,name:&str,kind:RelocKind){ self.rex(true,((d>>3)&1)==1,false,false); self.b(0x8D); self.b((((d&7) as u8)<<3)|5); self.emit_reloc32(name,kind,0); }
    /// `mov reg, [rip + GOT(sym)]`: the symbol's address, read out of the global
    /// offset table. The encoding is `lea_sym`'s with the load opcode, and the
    /// relocation that makes `[rip + disp]` a GOT entry rather than the symbol.
    pub fn mov_r64_sym_got(&mut self,d:u32,name:&str){ self.rex(true,((d>>3)&1)==1,false,false); self.b(0x8B); self.b((((d&7) as u8)<<3)|5); self.emit_reloc32(name,RelocKind::GotPcRel,0); }
    pub fn mov_r64_sym(&mut self,d:u32,name:&str,kind:RelocKind){ self.rex(true,((d>>3)&1)==1,false,false); self.b(0x8B); self.b((((d&7) as u8)<<3)|5); self.emit_reloc32(name,kind,0); }
    pub fn mov_mem_sym_r64(&mut self,m:Mem,src:u32){ self.op_rm(&[],0x89,true,src,m); }
    // SSE
    fn sse_op(&mut self, prefix:u8, op:u8, w:bool, dst:u32, src:u32){
        self.b(prefix);
        let rex_r=((dst>>3)&1)==1; let rex_b=((src>>3)&1)==1;
        if w||rex_r||rex_b { let mut v=0x40u8; if w{v|=8;} if rex_r{v|=4;} if rex_b{v|=1;} self.b(v); }
        self.b(0x0F); self.b(op); self.modrm_reg(dst,src);
    }
    pub fn movsd_xmm_mem(&mut self,d:u32,m:Mem){ self.sse_mem(0xF2,0x10,false,d,m); }
    pub fn movsd_mem_xmm(&mut self,m:Mem,s:u32){ self.sse_mem(0xF2,0x11,false,s,m); }
    pub fn movss_xmm_mem(&mut self,d:u32,m:Mem){ self.sse_mem(0xF3,0x10,false,d,m); }
    pub fn movss_mem_xmm(&mut self,m:Mem,s:u32){ self.sse_mem(0xF3,0x11,false,s,m); }
    pub fn movq_xmm_r64(&mut self,d:u32,s:u32){ self.movq_xmm_r64b(d,s); }
    pub fn movq_r64_xmm(&mut self,d:u32,s:u32){ self.b(0x66); let rex_r=((s>>3)&1)==1; let rex_b=((d>>3)&1)==1; if rex_r||rex_b||true {let mut v=0x48u8; if rex_r{v|=4;} if rex_b{v|=1;} self.b(v);} self.b(0x0F); self.b(0x7E); self.modrm_reg(d,s); }
    pub fn movq_xmm_r64b(&mut self,d:u32,s:u32){ self.b(0x66); let rex_r=((s>>3)&1)==1; let rex_b=((d>>3)&1)==1; let mut v=0x48u8; if rex_r{v|=4;} if rex_b{v|=1;} self.b(v); self.b(0x0F); self.b(0x6E); self.modrm_reg(d,s); }
    pub fn addsd(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x58,false,d,s);}
    pub fn subsd(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x5C,false,d,s);}
    pub fn mulsd(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x59,false,d,s);}
    pub fn divsd(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x5E,false,d,s);}
    pub fn addss(&mut self,d:u32,s:u32){self.sse_op(0xF3,0x58,false,d,s);}
    pub fn subss(&mut self,d:u32,s:u32){self.sse_op(0xF3,0x5C,false,d,s);}
    pub fn mulss(&mut self,d:u32,s:u32){self.sse_op(0xF3,0x59,false,d,s);}
    pub fn divss(&mut self,d:u32,s:u32){self.sse_op(0xF3,0x5E,false,d,s);}
    pub fn cvtsi2sd(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x2A,true,d,s);}
    pub fn cvtsi2ss(&mut self,d:u32,s:u32){self.sse_op(0xF3,0x2A,true,d,s);}
    pub fn cvtsd2ss(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x5A,false,d,s);}
    pub fn cvttsd2si(&mut self,d:u32,s:u32){self.sse_op(0xF2,0x2C,true,s,d);}
    pub fn cvttss2si(&mut self,d:u32,s:u32){self.sse_op(0xF3,0x2C,true,s,d);}
    pub fn ucomisd(&mut self,d:u32,s:u32){self.sse_op(0x66,0x2E,false,d,s);}
    // `ucomiss` is the single-precision `0F 2E` with **no** `0x66` prefix, the way
    // `xorps` carries none: with the prefix it is `ucomisd`, which compares the low
    // eight bytes of each register as a `double` and answered every `f32`
    // comparison from the bit patterns — `f32::NAN == f32::NAN` was true.
    pub fn ucomiss(&mut self,d:u32,s:u32){ let rex_r=((d>>3)&1)==1; let rex_b=((s>>3)&1)==1; if rex_r||rex_b { let mut v=0x40u8; if rex_r{v|=4;} if rex_b{v|=1;} self.b(v); } self.b(0x0F); self.b(0x2E); self.modrm_reg(d,s);}
    pub fn xorps(&mut self,d:u32,s:u32){self.b(0x0F); if ((d>>3)&1)==1||((s>>3)&1)==1 {let mut v=0x40u8; if ((d>>3)&1)==1{v|=4;} if ((s>>3)&1)==1{v|=1;} self.b(v);} self.b(0x57); self.modrm_reg(d,s);}
    fn sse_mem(&mut self,prefix:u8,op:u8,w:bool,reg:u32,m:Mem){
        self.b(prefix);
        let rex_r=((reg>>3)&1)==1;
        let rex_b=match m{Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_)=>((b>>3)&1)==1,_=>false};
        let rex_x=match m{Mem::BaseIdxDisp(_,ix,_)=>((ix>>3)&1)==1,_=>false};
        if w||rex_r||rex_b||rex_x{let mut v=0x40u8; if w{v|=8;} if rex_r{v|=4;} if rex_x{v|=2;} if rex_b{v|=1;} self.b(v);}
        self.b(0x0F); self.b(op);
        match m{
            Mem::Base(b)=>{ if (b&7)==5 {self.b((1<<6)|(((reg&7) as u8)<<3)|5); self.b(0);} else if (b&7)==4 {self.b(((reg&7) as u8)<<3|4); self.b(0x24);} else {self.b(((reg&7) as u8)<<3|(b as u8&7));} }
            Mem::BaseDisp(b,d)=>{ if d>=-128&&d<=127{self.b((1<<6)|(((reg&7) as u8)<<3)|(b as u8&7)); if (b&7)==4{self.b(0x24);} self.b(d as u8);} else {self.b((2<<6)|(((reg&7) as u8)<<3)|(b as u8&7)); if (b&7)==4{self.b(0x24);} let pos=self.here(); self.code.extend_from_slice(&d.to_le_bytes()); self.note_pool(b,pos,d);} }
            Mem::BaseIdxDisp(b,ix,d)=>{self.b((2<<6)|(((reg&7) as u8)<<3)|4); self.b((((ix&7) as u8)<<3)|(b as u8&7)); let pos=self.here(); self.code.extend_from_slice(&d.to_le_bytes()); self.note_pool(b,pos,d);}
            Mem::Rip=>{self.b(((reg&7) as u8)<<3|5); self.code.extend_from_slice(&0i32.to_le_bytes());}
            Mem::RipDisp(d)=>{self.b(((reg&7) as u8)<<3|5); self.code.extend_from_slice(&d.to_le_bytes());}
            Mem::Sym(n,k,a)=>{self.b(((reg&7) as u8)<<3|5); self.emit_reloc32(&n,k,a);}
        }
    }
    pub fn modrm_mem_pub(&mut self, reg: u32, m: Mem) {
        let r = reg & 7;
        match m {
            Mem::Base(b) => { if (b&7)==5 { self.b((1<<6)|(((r as u8))<<3)|5); self.b(0); } else if (b&7)==4 { self.b(((r as u8))<<3|4); self.b(0x24); } else { self.b(((r as u8))<<3|(b as u8&7)); } }
            Mem::BaseDisp(b,d) => { if d>=-128 && d<=127 { self.b((1<<6)|(((r as u8))<<3)|(b as u8&7)); if (b&7)==4 {self.b(0x24);} self.b(d as u8); } else { self.b((2<<6)|(((r as u8))<<3)|(b as u8&7)); if (b&7)==4 {self.b(0x24);} let pos=self.here(); self.code.extend_from_slice(&d.to_le_bytes()); self.note_pool(b,pos,d); } }
            Mem::BaseIdxDisp(b,ix,d) => { self.b((2<<6)|(((r as u8))<<3)|4); self.b((((ix&7) as u8)<<3)|(b as u8&7)); let pos=self.here(); self.code.extend_from_slice(&d.to_le_bytes()); self.note_pool(b,pos,d); }
            Mem::Rip => { self.b(((r as u8))<<3|5); self.code.extend_from_slice(&0i32.to_le_bytes()); }
            Mem::RipDisp(d) => { self.b(((r as u8))<<3|5); self.code.extend_from_slice(&d.to_le_bytes()); }
            Mem::Sym(n,k,a) => { self.b(((r as u8))<<3|5); self.emit_reloc32(&n,k,a); }
        }
    }
    /// Fill in every branch displacement once every label is placed.
    ///
    /// Each fixup carries the width of its own field, so a 1-byte `jmp8` displacement
    /// and a 4-byte `jmp` one are written by this one pass and cannot be confused:
    /// a rel32 written into a disp8 slot overwrites the three bytes of real code that
    /// follow it, which is corruption rather than a wrong branch.
    pub fn finish_fixups(&mut self)->Result<(),String>{
        for Fixup{at,width,label} in std::mem::take(&mut self.fixups){
            let target=*self.labels.get(&label).ok_or_else(||format!("undefined label {label}"))?;
            let bytes=displacement_bytes(at,target,width,&label)?;
            let start=at as usize;
            let emitted=self.code.len();
            let field=self.code.get_mut(start..start+bytes.len()).ok_or_else(||format!(
                "the {width}-byte displacement field of `{label}` at {start} runs past the {emitted} bytes emitted"
            ))?;
            field.copy_from_slice(&bytes);
        }
        Ok(())
    }
}

/// The little-endian displacement from the end of a `width`-byte field at `at` to
/// `target`, or a refusal when that distance is not representable in the field.
///
/// Both ends are offsets into one code buffer, so the subtraction is done in `i64`.
/// Computed in `i32` it wraps — a label at `0xffff_ffff` reads as a five-byte
/// backward branch — and a wrap here is a branch to the wrong place rather than an
/// error, which is why the result is range-checked instead of truncated.
fn displacement_bytes(at:u32,target:u32,width:u8,label:&str)->Result<Vec<u8>,String>{
    let distance=i64::from(target)-(i64::from(at)+i64::from(width));
    match width {
        1=>i8::try_from(distance).map(|v|v.to_le_bytes().to_vec()).map_err(|_|format!(
            "the branch to `{label}` is {distance} bytes away, which a 1-byte displacement cannot express: widen it to a `jmp`")),
        4=>i32::try_from(distance).map(|v|v.to_le_bytes().to_vec()).map_err(|_|format!(
            "the branch to `{label}` is {distance} bytes away, which a 4-byte displacement cannot express")),
        other=>Err(format!("a displacement field of {other} bytes, which no branch encoding has")),
    }
}
pub fn cc_e() -> u8 { 0x4 } pub fn cc_ne() -> u8 { 0x5 } pub fn cc_b() -> u8 { 0x2 } pub fn cc_ae() -> u8 { 0x3 } pub fn cc_be() -> u8 { 0x6 } pub fn cc_a() -> u8 { 0x7 } pub fn cc_s() -> u8 { 0x8 } pub fn cc_ns() -> u8 { 0x9 } pub fn cc_l() -> u8 { 0xC } pub fn cc_ge() -> u8 { 0xD } pub fn cc_le() -> u8 { 0xE } pub fn cc_g() -> u8 { 0xF } pub fn cc_p() -> u8 { 0xA } pub fn cc_np() -> u8 { 0xB }

impl Asm {
    pub fn raw(&mut self, b: &[u8]) { self.code.extend_from_slice(b); }
    pub fn ud2(&mut self) { self.raw(&[0x0F, 0x0B]); }
    pub fn int3(&mut self) { self.b(0xCC); }
    pub fn ret(&mut self) { self.b(0xC3); }
    pub fn leave(&mut self) { self.b(0xC9); }
    pub fn nop(&mut self) { self.b(0x90); }
    pub fn mov_rsp_rbp(&mut self) { self.raw(&[0x48, 0x89, 0xEC]); }
    pub fn add_rsp_imm(&mut self, v: i32) { if v == 0 { return; } if (-128..=127).contains(&v) { self.raw(&[0x48, 0x83, 0xC4, v as u8]); } else { self.raw(&[0x48, 0x81, 0xC4]); self.code.extend_from_slice(&v.to_le_bytes()); } }
    pub fn sub_rsp_imm(&mut self, v: i32) { if v == 0 { return; } if (-128..=127).contains(&v) { self.raw(&[0x48, 0x83, 0xEC, v as u8]); } else { self.raw(&[0x48, 0x81, 0xEC]); self.code.extend_from_slice(&v.to_le_bytes()); } }
    // `test dword ptr [rsp], 0` (F7 /0, imm32 0): touches the page without
    // writing it, so probing never disturbs a slot's soon-to-be value.
    pub fn test_mem_rsp(&mut self) { self.raw(&[0xF7, 0x04, 0x24, 0x00, 0x00, 0x00, 0x00]); }
    /// Subtract `v` from rsp, touching every 4 KiB page on the way when the
    /// frame is at least one page. A single `sub rsp, huge` can jump past
    /// the Linux stack guard region without touching the intermediate
    /// pages, so the first real stack access faults instead of growing the
    /// stack; probing page by page grows it, as rustc's `__rust_probestack`
    /// does. Straight-line (the loop is unrolled at emit time): no register
    /// is clobbered and no label fixup is needed in the prologue.
    pub fn emit_probe_sub_rsp(&mut self, v: i32) {
        if v <= 0 { return; }
        // One `sub rsp, imm32` is a field a re-laid-out pool can move; a page probe
        // is a straight line of them and its *length* depends on the frame, so it
        // is not patchable and `lower_define` falls back to a second pass for it.
        if v > 127 && v < 4096 { self.frame_imm = Some(self.here() + 3); }
        let mut remaining = v;
        while remaining >= 4096 {
            self.sub_rsp_imm(4096);
            self.test_mem_rsp();
            remaining -= 4096;
        }
        if remaining > 0 { self.sub_rsp_imm(remaining); }
    }
    pub fn xor_eax_eax(&mut self) { self.raw(&[0x31, 0xC0]); }
    pub fn xor_r64_r64(&mut self, d: u32, s: u32) { self.alu_rr(0x31, true, d, s); }
    pub fn or_r64_r64(&mut self, d: u32, s: u32) { self.alu_rr(0x09, true, d, s); }
    pub fn add_r64_imm32(&mut self, d: u32, v: i32) { self.rex(true, false, false, (d>>3)&1==1); if (-128..=127).contains(&v) { self.b(0x83); self.reg_reg(0, d); self.b(v as u8); } else { self.b(0x81); self.reg_reg(0, d); self.code.extend_from_slice(&v.to_le_bytes()); } }
    pub fn sub_r64_imm32(&mut self, d: u32, v: i32) { self.rex(true, false, false, (d>>3)&1==1); if (-128..=127).contains(&v) { self.b(0x83); self.reg_reg(5, d); self.b(v as u8); } else { self.b(0x81); self.reg_reg(5, d); self.code.extend_from_slice(&v.to_le_bytes()); } }
    pub fn cmp_r64_imm32(&mut self, d: u32, v: i32) { self.rex(true, false, false, (d>>3)&1==1); if (-128..=127).contains(&v) { self.b(0x83); self.reg_reg(7, d); self.b(v as u8); } else { self.b(0x81); self.reg_reg(7, d); self.code.extend_from_slice(&v.to_le_bytes()); } }
    pub fn test_r64_imm32(&mut self, d: u32, v: i32) { self.rex(true, false, false, (d>>3)&1==1); self.b(0xF7); self.reg_reg(0, d); self.code.extend_from_slice(&v.to_le_bytes()); }
    pub fn and_r64_imm32(&mut self, d: u32, v: i32) { self.rex(true, false, false, (d>>3)&1==1); if (-128..=127).contains(&v) { self.b(0x83); self.reg_reg(4, d); self.b(v as u8); } else { self.b(0x81); self.reg_reg(4, d); self.code.extend_from_slice(&v.to_le_bytes()); } }
    pub fn shl_r64_imm(&mut self, d: u32, n: u8) { self.rex(true,false,false,(d>>3)&1==1); self.b(0xC1); self.reg_reg(4,d); self.b(n); }
    pub fn shr_r64_imm(&mut self, d: u32, n: u8) { self.rex(true,false,false,(d>>3)&1==1); self.b(0xC1); self.reg_reg(5,d); self.b(n); }
    pub fn sar_r64_imm(&mut self, d: u32, n: u8) { self.rex(true,false,false,(d>>3)&1==1); self.b(0xC1); self.reg_reg(7,d); self.b(n); }
    pub fn movzx_r64_r8(&mut self, d: u32, s: u32) { self.rex(true, ((d>>3)&1)==1, false, ((s>>3)&1)==1); self.raw(&[0x0F, 0xB6]); self.modrm_reg(d, s); }
    pub fn movsx_r64_r8(&mut self, d: u32, s: u32) { self.rex(true, ((d>>3)&1)==1, false, ((s>>3)&1)==1); self.raw(&[0x0F, 0xBE]); self.modrm_reg(d, s); }
    pub fn movzx_r64_r16(&mut self, d: u32, s: u32) { self.rex(true, ((d>>3)&1)==1, false, ((s>>3)&1)==1); self.raw(&[0x0F, 0xB7]); self.modrm_reg(d, s); }
    pub fn movsx_r64_r16(&mut self, d: u32, s: u32) { self.rex(true, ((d>>3)&1)==1, false, ((s>>3)&1)==1); self.raw(&[0x0F, 0xBF]); self.modrm_reg(d, s); }
    pub fn movsx_r64_r32(&mut self, d: u32, s: u32) { self.movsx_r64_r32_impl(d,s); }
    pub fn movsx_r64_r32_impl(&mut self, d: u32, s: u32) { self.rex(true, ((d>>3)&1)==1, false, ((s>>3)&1)==1); self.b(0x63); self.modrm_reg(d, s); }
    pub fn movsxd_r64_r32(&mut self, d: u32, s: u32) { self.rex(true, ((d>>3)&1)==1, false, ((s>>3)&1)==1); self.b(0x63); self.modrm_reg(d, s); }
    pub fn cdqe(&mut self) { self.b(0x48); self.b(0x98); }
    pub fn cqo(&mut self) { self.b(0x48); self.b(0x99); }
    pub fn mul_r64(&mut self, s: u32) { self.rex(true,false,false,(s>>3)&1==1); self.b(0xF7); self.reg_reg(4,s); }
    pub fn div_r64(&mut self, s: u32) { self.rex(true,false,false,(s>>3)&1==1); self.b(0xF7); self.reg_reg(6,s); }
    pub fn idiv_r64(&mut self, s: u32) { self.rex(true,false,false,(s>>3)&1==1); self.b(0xF7); self.reg_reg(7,s); }
    pub fn adc_r64_r64(&mut self, d: u32, s: u32) { self.alu_rr(0x11, true, d, s); }
    pub fn sbb_r64_r64(&mut self, d: u32, s: u32) { self.alu_rr(0x19, true, d, s); }
    pub fn setcc_r8(&mut self, cc: u8, d: u32) { self.rex_opt(false,false,false,(d>>3)&1==1,Self::byte_needs_rex(d)); self.raw(&[0x0F, 0x90 | cc]); self.reg_reg(0, d); }
    pub fn cmov_r64_r64(&mut self, cc: u8, d: u32, s: u32) { self.rex(true, ((s>>3)&1)==1, false, ((d>>3)&1)==1); self.raw(&[0x0F, 0x40 | cc]); self.modrm_reg(s, d); }
    pub fn bsf_r64_r64(&mut self, d: u32, s: u32) { self.rex(true, ((s>>3)&1)==1, false, ((d>>3)&1)==1); self.raw(&[0x0F, 0xBC]); self.modrm_reg(d, s); }
    pub fn bsr_r64_r64(&mut self, d: u32, s: u32) { self.rex(true, ((s>>3)&1)==1, false, ((d>>3)&1)==1); self.raw(&[0x0F, 0xBD]); self.modrm_reg(d, s); }
    pub fn lock_xadd_r64_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.rex(true, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.raw(&[0x0F, 0xC1]); self.modrm_mem_pub(s, m); }
    pub fn lock_xchg_r64_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.op_rm(&[], 0x87, true, s, m); }
    pub fn lock_xadd_r32_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.rex(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.raw(&[0x0F, 0xC1]); self.modrm_mem_pub(s, m); }
    pub fn lock_xadd_r8_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.rex_opt(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }, Self::byte_needs_rex(s)); self.raw(&[0x0F, 0xC0]); self.modrm_mem_pub(s, m); }
    /// `lock xadd r/m16, r16` and `lock xchg r/m16, r16`: the 32-bit forms with the
    /// `0x66` operand-size prefix. Like the exchange, a 16-bit read-modify-write that
    /// fell through to the 64-bit form carried into the two bytes beside the cell: a
    /// `fetch_add(1)` on a `u16` at 0xFFFF incremented its neighbour from 7 to 8.
    pub fn lock_xadd_r16_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.b(0x66); self.rex(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.raw(&[0x0F, 0xC1]); self.modrm_mem_pub(s, m); }
    pub fn lock_xchg_r16_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.b(0x66); self.rex(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.b(0x87); self.modrm_mem_pub(s, m); }
    pub fn lock_xchg_r32_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.op_rm(&[], 0x87, false, s, m); }
    pub fn lock_xchg_r8_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.op_rm_b(&[], 0x86, false, s, m, true); }
    pub fn cmpxchg_r64_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.rex(true, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.raw(&[0x0F, 0xB1]); self.modrm_mem_pub(s, m); }
    pub fn cmpxchg_r8_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.rex_opt(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }, Self::byte_needs_rex(s)); self.raw(&[0x0F, 0xB0]); self.modrm_mem_pub(s, m); }
    pub fn cmpxchg_r32_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.rex(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.raw(&[0x0F, 0xB1]); self.modrm_mem_pub(s, m); }
    /// `lock cmpxchg r/m16, r16`: the same opcode as the 32- and 64-bit forms with
    /// the `0x66` operand-size prefix, which is what makes it touch two bytes and
    /// not four. Without it a 16-bit exchange reads and writes the cell's eight
    /// neighbours as well, so it can fail on bytes the program never wrote — the
    /// defect that made `AtomicU16::compare_exchange` report `Ok` and store nothing.
    pub fn cmpxchg_r16_mem(&mut self, m: Mem, s: u32) { self.b(0xF0); self.b(0x66); self.rex(false, ((s>>3)&1)==1, false, match &m { Mem::Base(b)|Mem::BaseDisp(b,_)|Mem::BaseIdxDisp(b,_,_) => ((b>>3)&1)==1, _ => false }); self.raw(&[0x0F, 0xB1]); self.modrm_mem_pub(s, m); }
    pub fn mock_xor_sign64(&mut self) { self.raw(&[0x49,0xBB]); self.code.extend_from_slice(&0x8000000000000000u64.to_le_bytes()); self.xor_r64_r64(RAX,R11); }
    pub fn rcl_r64_cl(&mut self, d: u32) { self.rex(true,false,false,(d>>3)&1==1); self.b(0xD3); self.reg_reg(2,d); }
    pub fn rcr_r64_cl(&mut self, d: u32) { self.rex(true,false,false,(d>>3)&1==1); self.b(0xD3); self.reg_reg(3,d); }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `jmp8` fixes up **one** byte. A rel32 written into its disp8 slot would
    /// overwrite the three bytes of real code after it, which corrupts the text
    /// rather than mis-branching, so the two `nop`s here are part of the assertion.
    #[test]
    fn a_jmp8_fixup_writes_only_its_own_byte() {
        let mut asm = Asm::new();
        asm.jmp8("target");
        asm.b(0x90);
        asm.b(0x90);
        asm.label("target");
        asm.finish_fixups().expect("the displacement fits a disp8");
        // `EB 02 90 90`: the label sits two bytes past the end of the jump.
        assert_eq!(asm.code, vec![0xEB, 0x02, 0x90, 0x90]);
    }

    /// A `jmp` fixes up four bytes and leaves what follows alone.
    #[test]
    fn a_rel32_fixup_writes_its_own_four_bytes() {
        let mut asm = Asm::new();
        asm.jmp_label("target");
        asm.b(0x90);
        asm.label("target");
        asm.finish_fixups().expect("the displacement fits a rel32");
        assert_eq!(asm.code, vec![0xE9, 0x01, 0x00, 0x00, 0x00, 0x90]);
    }

    /// A label at the top of the offset space is 4 GiB away, not negative. Computed
    /// in `i32` — `(target as i32).wrapping_sub(...)` — it reads as a five-byte
    /// backward branch and is emitted silently; it must be a refusal instead. The
    /// label offset is placed by hand because a real 2 GiB text section is not
    /// something a test can allocate.
    #[test]
    fn a_distance_past_i32_is_a_refusal_not_a_wrap() {
        let mut asm = Asm::new();
        asm.jmp_label("far");
        asm.labels.insert("far".to_owned(), u32::MAX);
        let refused = asm.finish_fixups().expect_err("4 GiB is not a rel32");
        assert!(refused.contains("cannot express"), "{refused}");
        assert_eq!(asm.code, vec![0xE9, 0x00, 0x00, 0x00, 0x00], "a refused fixup leaves the field as it was");
    }

    /// The largest displacement a rel32 can express still lands exactly.
    #[test]
    fn the_far_edge_of_a_rel32_is_still_emitted() {
        let mut asm = Asm::new();
        asm.jmp_label("edge");
        asm.labels.insert("edge".to_owned(), i32::MAX as u32 + 5);
        asm.finish_fixups().expect("`i32::MAX` bytes away is representable");
        assert_eq!(&asm.code[1..5], &[0xFF, 0xFF, 0xFF, 0x7F]);
    }

    /// `jmp8`'s own range is 127 bytes forward, and past it the answer is a refusal
    /// that names the widening rather than a truncated displacement.
    #[test]
    fn a_jmp8_past_its_range_is_a_refusal() {
        let mut asm = Asm::new();
        asm.jmp8("far");
        asm.labels.insert("far".to_owned(), 1000);
        let refused = asm.finish_fixups().expect_err("1000 bytes is not a disp8");
        assert!(refused.contains("1-byte displacement"), "{refused}");
    }

    /// A fixup whose field runs past the emitted bytes is a refusal, where the
    /// slice assignment it replaces would have panicked.
    #[test]
    fn a_fixup_past_the_end_of_the_text_is_a_refusal() {
        let mut asm = Asm::new();
        asm.jmp_label("target");
        asm.code.truncate(2);
        asm.label("target");
        let refused = asm.finish_fixups().expect_err("two bytes cannot hold a rel32 field");
        assert!(refused.contains("runs past"), "{refused}");
    }
}
