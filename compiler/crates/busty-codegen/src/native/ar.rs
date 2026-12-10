//! In-process GNU `ar` writer (`!<arch>\n`, `/` symbol index, BSD long names
//! avoided via SysV `//` string table). No `ar` subprocess for `.rlib`s.
use std::collections::BTreeMap;

pub struct Member { pub name: String, pub data: Vec<u8>, pub mtime: u64 }

fn header(name_field: &str, size: usize, mtime: u64) -> Vec<u8> {
    let mut h = format!("{:<16}{:<12}{:<6}{:<6}{:<8}{:<10}`\n", name_field, mtime, 0, 0, 100644, size);
    h.truncate(60);
    h.into_bytes()
}
fn pad(v: &mut Vec<u8>) { if v.len() % 2 == 1 { v.push(b'\n'); } }

/// Build a GNU ar archive. `members` in order; symbol index lists every
/// global/weak symbol we know from `symbols` (name -> member index).
pub fn build_archive(members: &[Member], symbols: &[(String, usize)]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"!<arch>\n");
    // Long-name string table if any name > 15 chars or contains space.
    let needs_strtab = members.iter().any(|m| m.name.len() > 15 || m.name.contains(' '));
    let mut strtab: Vec<u8> = Vec::new();
    let mut name_off: Vec<usize> = Vec::new();
    if needs_strtab {
        for m in members { name_off.push(strtab.len()); strtab.extend_from_slice(m.name.as_bytes()); strtab.extend_from_slice(b"/\n"); }
    } else { name_off = vec![0; members.len()]; }
    // Symbol index `/`
    let mut by_member: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for (sym, mi) in symbols { by_member.entry(*mi).or_default().push(sym.clone()); }
    // GNU index format: u32 BE count, u32 BE offsets[], then NUL-terminated strings.
    // Offsets depend on member header positions, which depend on index size (fixed-point):
    // index size is known once we know string bytes + count, independent of offsets.
    if !symbols.is_empty() {
        let mut strings: Vec<u8> = Vec::new();
        // order: by member offset order as they appear? GNU ar sorts by symbol? Keep given order grouped.
        let ordered: Vec<&(String, usize)> = symbols.iter().collect();
        for (s, _) in &ordered { strings.extend_from_slice(s.as_bytes()); strings.push(0); }
        let index_data_len = 4 + 4 * ordered.len() + strings.len();
        // compute member offsets: header(8) + index member(60+data+pad) + strtab member if any
        let mut off = 8usize + 60 + index_data_len + (index_data_len % 2);
        let mut member_offsets: Vec<usize> = Vec::new();
        if needs_strtab { off += 60 + strtab.len() + (strtab.len() % 2); }
        for m in members { member_offsets.push(off); off += 60 + m.data.len() + (m.data.len() % 2); }
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&(ordered.len() as u32).to_be_bytes());
        for (_, mi) in &ordered { data.extend_from_slice(&(member_offsets[*mi] as u32).to_be_bytes()); }
        data.extend_from_slice(&strings);
        out.extend_from_slice(&header("/", data.len(), 0));
        out.extend_from_slice(&data); pad(&mut out);
    }
    if needs_strtab {
        out.extend_from_slice(&header("//", strtab.len(), 0));
        out.extend_from_slice(&strtab); pad(&mut out);
    }
    for (i, m) in members.iter().enumerate() {
        let field = if needs_strtab { format!("/{}", name_off[i]) } else if m.name.len() <= 15 && !m.name.contains(' ') { format!("{}/", m.name) } else { format!("/{}", name_off[i]) };
        out.extend_from_slice(&header(&field, m.data.len(), m.mtime));
        out.extend_from_slice(&m.data); pad(&mut out);
    }
    out
}

/// Extract global symbols from an ELF object we emitted (parse symtab/strtab).
pub fn symbols_of(data: &[u8]) -> Vec<String> {
    let mut v = Vec::new();
    if data.len() < 64 || &data[0..4] != b"\x7fELF" { return v; }
    let rd16 = |o: usize| u16::from_le_bytes([data[o], data[o+1]]);
    let rd32 = |o: usize| u32::from_le_bytes([data[o], data[o+1], data[o+2], data[o+3]]);
    let rd64 = |o: usize| u64::from_le_bytes(data[o..o+8].try_into().unwrap());
    let shoff = rd64(40) as usize; let shentsize = rd16(58) as usize; let shnum = rd16(60) as usize;
    // find symtab (type 2) and its linked strtab
    for i in 0..shnum {
        let b = shoff + i * shentsize;
        if b + 64 > data.len() { break; }
        let ty = rd32(b + 4);
        if ty != 2 { continue; }
        let link = rd32(b + 40) as usize;
        let off = rd64(b + 24) as usize; let size = rd64(b + 32) as usize; let entsize = rd64(b + 56) as usize;
        let sb = shoff + link * shentsize;
        let soff = rd64(sb + 24) as usize;
        if entsize == 0 { continue; }
        let n = size / entsize as usize;
        for j in 0..n {
            let s = off + j * entsize;
            if s + 24 > data.len() { break; }
            let name_off = rd32(s) as usize;
            let info = data[s + 4]; let bind = info >> 4;
            if bind == 0 { continue; }
            let shndx = rd16(s + 6);
            if shndx == 0 { continue; } // undefined
            if name_off == 0 { continue; }
            let start = soff + name_off;
            if start >= data.len() { continue; }
            let end = data[start..].iter().position(|&c| c == 0).map(|p| start + p).unwrap_or(data.len());
            if let Ok(sname) = std::str::from_utf8(&data[start..end]) { if !sname.is_empty() { v.push(sname.to_string()); } }
        }
    }
    v
}
