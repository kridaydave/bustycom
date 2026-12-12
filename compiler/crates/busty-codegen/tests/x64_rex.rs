//! The 8-bit register forms of the x86-64 assembler, checked against GNU `as`.
//!
//! `al`, `cl`, `dl` and `bl` are register numbers 0..3. Numbers 4..7 are the
//! legacy high bytes `ah`, `ch`, `dh`, `bh` — unless a REX prefix is present, and
//! then they are `spl`, `bpl`, `sil`, `dil`. The assembler's byte constants name
//! the REX forms, so every 8-bit operand numbered 4..7 must carry a prefix: a
//! REX-bit test on the register number alone is not enough, because the required
//! prefix here has every bit clear (plain 0x40).
//!
//! Getting this wrong is silent. `mov_mem_r8(m, RSI)` without the prefix is
//! `mov %dh, m` — the top byte of RDX written into the destination — which is how
//! a one-byte overflow-flag store broke `i128` outright. Every call site passed
//! RAX at the time, so nothing caught it, and a test that covers only RAX would
//! not catch it either: this one walks all eight byte registers in both
//! directions, and compares the bytes `busty` emits against what `as` emits for
//! the same instruction.

use busty_codegen::native::elf64::RelocKind;
use busty_codegen::native::x64::{self, Asm, Mem};

/// Every byte register, as (assembler register number, AT&T name).
const BYTE_REGS: [(u32, &str); 8] = [
    (x64::RAX, "al"),
    (x64::RCX, "cl"),
    (x64::RDX, "dl"),
    (x64::RBX, "bl"),
    (x64::RSP, "spl"),
    (x64::RBP, "bpl"),
    (x64::RSI, "sil"),
    (x64::RDI, "dil"),
];

fn emitted(f: impl FnOnce(&mut Asm)) -> Vec<u8> {
    let mut a = Asm::new();
    f(&mut a);
    a.code
}

/// One instruction per case: the source line `as` assembles, and the bytes
/// `busty` emits for the same instruction.
fn cases() -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = Vec::new();
    for (r, n) in BYTE_REGS {
        // Byte store and byte load through every addressing mode op_rm has.
        for (to_mem, from_mem) in [
            (Mem::Base(x64::RSI), "(%rsi)"),
            (Mem::BaseDisp(x64::RBP, 0x18), "0x18(%rbp)"),
            (Mem::BaseDisp(x64::R13, 0x400), "0x400(%r13)"),
            (Mem::Base(x64::RSP), "(%rsp)"),
            (Mem::Base(x64::R12), "(%r12)"),
            (Mem::BaseIdxDisp(x64::RDI, x64::RAX, 0x400), "0x400(%rdi,%rax,1)"),
            (Mem::RipDisp(0x10), "0x10(%rip)"),
        ] {
            let m = to_mem.clone();
            v.push((format!("mov %{n}, {from_mem}"), emitted(move |a| a.mov_mem_r8(m, r))));
            let m = to_mem.clone();
            v.push((format!("mov {from_mem}, %{n}"), emitted(move |a| a.mov_r8_mem(r, m))));
        }
        // The 8-bit ALU forms: reg-to-memory and reg-to-reg.
        v.push((format!("add %{n}, (%rsi)"), emitted(move |a| a.alu_rm(0x00, false, r, Mem::Base(x64::RSI)))));
        v.push((format!("cmp %{n}, (%rsi)"), emitted(move |a| a.alu_rm(0x38, false, r, Mem::Base(x64::RSI)))));
        v.push((format!("add %{n}, %al"), emitted(move |a| a.alu_rr(0x00, false, x64::RAX, r))));
        // Everything else that can address a byte register.
        v.push((format!("sete %{n}"), emitted(move |a| a.setcc_r8(x64::cc_e(), r))));
        v.push((format!("neg %{n}"), emitted(move |a| a.neg_r8(r))));
        v.push((format!("shl %cl, %{n}"), emitted(move |a| a.shl8_cl(r))));
        v.push((format!("shr %cl, %{n}"), emitted(move |a| a.shr8_cl(r))));
        v.push((format!("sar %cl, %{n}"), emitted(move |a| a.sar8_cl(r))));
        v.push((format!("movzbq %{n}, %rax"), emitted(move |a| a.movzx_r64_r8(x64::RAX, r))));
        v.push((format!("movsbq %{n}, %rax"), emitted(move |a| a.movsx_r64_r8(x64::RAX, r))));
        v.push((format!("lock xchg %{n}, (%rsi)"), emitted(move |a| a.lock_xchg_r8_mem(Mem::Base(x64::RSI), r))));
        v.push((format!("lock xadd %{n}, (%rsi)"), emitted(move |a| a.lock_xadd_r8_mem(Mem::Base(x64::RSI), r))));
        v.push((format!("lock cmpxchg %{n}, (%rsi)"), emitted(move |a| a.cmpxchg_r8_mem(Mem::Base(x64::RSI), r))));
    }
    v
}

/// Assemble `source` with GNU `as` and read the bytes of each instruction back
/// out of the object with `objdump -d`.
fn gas_encodings(source: &[String]) -> Vec<Vec<u8>> {
    let dir = std::env::temp_dir().join(format!("busty-x64-rex-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("create the probe directory");
    let s = dir.join("probe.s");
    let o = dir.join("probe.o");
    let mut text = String::from(".text\n.globl _start\n_start:\n");
    for line in source {
        text.push_str("  ");
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&s, text).expect("write the probe source");
    let st = std::process::Command::new("as")
        .arg("--64")
        .arg("-o")
        .arg(&o)
        .arg(&s)
        .output()
        .expect("GNU `as` is required: this test compares busty's encodings against the assembler rustc's own builds use");
    assert!(st.status.success(), "as refused the probe:\n{}", String::from_utf8_lossy(&st.stderr));
    let dis = std::process::Command::new("objdump")
        .arg("-d")
        .arg(&o)
        .output()
        .expect("objdump is required beside as");
    assert!(dis.status.success(), "objdump failed on the probe");
    let mut out: Vec<Vec<u8>> = Vec::new();
    for line in String::from_utf8_lossy(&dis.stdout).lines() {
        let mut fields = line.splitn(3, '\t');
        let addr = fields.next().unwrap_or("");
        if !addr.trim_end().ends_with(':') {
            continue;
        }
        let raw = fields.next().unwrap_or("").trim();
        if raw.is_empty() {
            continue;
        }
        let bytes: Vec<u8> = raw
            .split_whitespace()
            .map(|h| u8::from_str_radix(h, 16).expect("a hex byte from objdump"))
            .collect();
        // A line with a third field starts an instruction; a bare `addr: bytes`
        // line continues the one before it (objdump wraps past seven bytes).
        if fields.next().is_some() {
            out.push(bytes);
        } else {
            out.last_mut().expect("an instruction to continue").extend(bytes);
        }
    }
    out
}

#[test]
fn every_byte_register_matches_gnu_as() {
    let cases = cases();
    let source: Vec<String> = cases.iter().map(|(src, _)| src.clone()).collect();
    let gas = gas_encodings(&source);
    assert_eq!(gas.len(), cases.len(), "objdump returned one instruction per source line");
    let mut wrong = Vec::new();
    for ((src, ours), theirs) in cases.iter().zip(gas.iter()) {
        if ours != theirs {
            wrong.push(format!(
                "{src:<26} busty {}  as {}",
                hex(ours),
                hex(theirs)
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} of {} byte-register instructions disagree with GNU `as`:\n{}",
        wrong.len(),
        cases.len(),
        wrong.join("\n")
    );
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
}

/// RIP-relative and symbolic byte stores go through the same prefix decision;
/// `as` writes the relocation's disp as zero while busty folds the addend into
/// it, so these are pinned by their prefix, opcode and ModRM instead.
#[test]
fn symbolic_byte_store_carries_the_prefix() {
    let sil = emitted(|a| a.mov_mem_r8(Mem::Sym("busty_flag".to_string(), RelocKind::Pc32, 0), x64::RSI));
    assert_eq!(&sil[..3], &[0x40, 0x88, 0x35], "mov %sil, busty_flag(%rip): {}", hex(&sil));
    let al = emitted(|a| a.mov_mem_r8(Mem::Sym("busty_flag".to_string(), RelocKind::Pc32, 0), x64::RAX));
    assert_eq!(&al[..2], &[0x88, 0x05], "mov %al, busty_flag(%rip): {}", hex(&al));
    let sil = emitted(|a| a.mov_r8_mem(x64::RSI, Mem::Rip));
    assert_eq!(&sil[..3], &[0x40, 0x8A, 0x35], "mov busty(%rip), %sil: {}", hex(&sil));
}

/// The prefix is there because the operand is eight bits wide, not because the
/// register number is: `rsi`/`rdi`/`rsp`/`rbp` in a 16/32/64-bit instruction
/// need no prefix, and neither does `al`/`cl`/`dl`/`bl` in an 8-bit one.
#[test]
fn wide_and_low_byte_operands_carry_no_prefix() {
    assert_eq!(emitted(|a| a.mov_mem_r64(Mem::Base(x64::RDI), x64::RSI)), vec![0x48, 0x89, 0x37]);
    assert_eq!(emitted(|a| a.mov_mem_r32(Mem::Base(x64::RDI), x64::RSI)), vec![0x89, 0x37]);
    assert_eq!(emitted(|a| a.mov_mem_r16(Mem::Base(x64::RDI), x64::RSI)), vec![0x66, 0x89, 0x37]);
    assert_eq!(emitted(|a| a.mov_r64_mem(x64::RSI, Mem::Base(x64::RDI))), vec![0x48, 0x8B, 0x37]);
    assert_eq!(emitted(|a| a.mov_r32_mem(x64::RSI, Mem::Base(x64::RDI))), vec![0x8B, 0x37]);
    assert_eq!(emitted(|a| a.mov_r16_mem(x64::RSI, Mem::Base(x64::RDI))), vec![0x66, 0x8B, 0x37]);
    // The four registers that needed no prefix all along.
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RAX)), vec![0x88, 0x06]);
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RCX)), vec![0x88, 0x0E]);
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RDX)), vec![0x88, 0x16]);
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RBX)), vec![0x88, 0x1E]);
    assert_eq!(emitted(|a| a.setcc_r8(x64::cc_e(), x64::RAX)), vec![0x0F, 0x94, 0xC0]);
    // …and the four that do get one, with the byte register in the r/m field.
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RSP)), vec![0x40, 0x88, 0x26]);
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RBP)), vec![0x40, 0x88, 0x2E]);
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RSI)), vec![0x40, 0x88, 0x36]);
    assert_eq!(emitted(|a| a.mov_mem_r8(Mem::Base(x64::RSI), x64::RDI)), vec![0x40, 0x88, 0x3E]);
    assert_eq!(emitted(|a| a.setcc_r8(x64::cc_e(), x64::RSI)), vec![0x40, 0x0F, 0x94, 0xC6]);
}
