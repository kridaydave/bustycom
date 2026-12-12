//! In-process GNU `ar` writer (`!<arch>\n`, `/` symbol index, BSD long names
//! avoided via SysV `//` string table). No `ar` subprocess for `.rlib`s.
use std::collections::BTreeMap;
use std::io::{BufWriter, Write};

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


/// One archive member whose bytes stay on disk: only its name and size are
/// resident while the archive is written. `bytes` is the fallback payload for
/// members that never reached a file (unit tests).
pub struct MemberRef<'a> {
    pub name: &'a str,
    pub path: Option<&'a str>,
    pub bytes: &'a [u8],
    pub mtime: u64,
}

/// Write a GNU ar archive to `writer`, streaming each member's payload from
/// disk (or its in-memory fallback) instead of holding every object in RAM.
/// Byte-for-byte the same archive `build_archive` produces for the same
/// members and symbols: names, sizes, symbol index and string table are all
/// computed from pass-1 metadata before any payload is copied.
pub fn write_archive_streaming<W: Write>(
    writer: &mut W,
    members: &[MemberRef<'_>],
    symbols: &[(String, u32)],
) -> std::io::Result<()> {
    // Long-name string table if any name > 15 chars or contains space.
    let needs_strtab = members.iter().any(|m| m.name.len() > 15 || m.name.contains(' '));
    let mut strtab: Vec<u8> = Vec::new();
    let mut name_off: Vec<usize> = Vec::new();
    if needs_strtab {
        for m in members { name_off.push(strtab.len()); strtab.extend_from_slice(m.name.as_bytes()); strtab.extend_from_slice(b"/\n"); }
    } else { name_off = vec![0; members.len()]; }
    let sizes: Vec<usize> = members.iter().map(|m| m.size()).collect();
    writer.write_all(b"!<arch>\n")?;
    if !symbols.is_empty() {
        let mut strings: Vec<u8> = Vec::new();
        for (s, _) in symbols { strings.extend_from_slice(s.as_bytes()); strings.push(0); }
        let index_data_len = 4 + 4 * symbols.len() + strings.len();
        // Member offsets depend on the index size, which is fixed-point known
        // before any offset: header(8) + index member + strtab member.
        let mut off = 8usize + 60 + index_data_len + (index_data_len % 2);
        let mut member_offsets: Vec<usize> = Vec::new();
        if needs_strtab { off += 60 + strtab.len() + (strtab.len() % 2); }
        for sz in &sizes { member_offsets.push(off); off += 60 + sz + (sz % 2); }
        let mut data: Vec<u8> = Vec::new();
        data.extend_from_slice(&(symbols.len() as u32).to_be_bytes());
        for (_, mi) in symbols { data.extend_from_slice(&(member_offsets[*mi as usize] as u32).to_be_bytes()); }
        data.extend_from_slice(&strings);
        writer.write_all(&header("/", data.len(), 0))?;
        writer.write_all(&data)?;
        if data.len() % 2 == 1 { writer.write_all(b"\n")?; }
    }
    if needs_strtab {
        writer.write_all(&header("//", strtab.len(), 0))?;
        writer.write_all(&strtab)?;
        if strtab.len() % 2 == 1 { writer.write_all(b"\n")?; }
    }
    for (i, m) in members.iter().enumerate() {
        let field = if needs_strtab { format!("/{}", name_off[i]) } else if m.name.len() <= 15 && !m.name.contains(' ') { format!("{}/", m.name) } else { format!("/{}", name_off[i]) };
        writer.write_all(&header(&field, sizes[i], m.mtime))?;
        m.write_payload_to(writer)?;
        if sizes[i] % 2 == 1 { writer.write_all(b"\n")?; }
    }
    Ok(())
}

impl MemberRef<'_> {
    fn size(&self) -> usize {
        match self.path {
            Some(path) => std::fs::metadata(path).map(|m| m.len() as usize).unwrap_or(self.bytes.len()),
            None => self.bytes.len(),
        }
    }
    fn write_payload_to<W: Write>(&self, writer: &mut W) -> std::io::Result<()> {
        match self.path {
            Some(path) => {
                let mut f = std::fs::File::open(path)?;
                std::io::copy(&mut f, writer)?;
                Ok(())
            }
            None => writer.write_all(self.bytes),
        }
    }
}

/// Stream an archive of on-disk objects to `out`: pass 1 reads each object
/// once to harvest its symbols (one buffer, reused), pass 2 copies each
/// object straight from its file into the archive. At most one object plus
/// the symbol/index tables are resident at any time, however many members
/// the archive has.
pub fn archive_files_to(out: &std::path::Path, members: &[MemberRef<'_>]) -> std::io::Result<()> {
    // Harvest symbols without materialising any object: read only the ELF
    // header, section headers, symbol table and its string table — the
    // sections that name the globals — instead of `read_to_end` on every
    // member (the previous pass-1 held one whole object at a time, but worse,
    // its `Vec` grew to the largest object and stayed resident, and the
    // `symbols` table itself is sized by the member count). The tables below
    // are O(symbols + members) in name bytes only.
    let mut symbols: Vec<(String, u32)> = Vec::new();
    for (i, m) in members.iter().enumerate() {
        match m.path {
            Some(path) if std::path::Path::new(path).is_file() => {
                for s in symbols_of_file(path)? { symbols.push((s, i as u32)); }
            }
            _ => {
                for s in symbols_of(m.bytes) { symbols.push((s, i as u32)); }
            }
        }
    }
    let file = std::fs::File::create(out)?;
    let mut writer = BufWriter::new(file);
    write_archive_streaming(&mut writer, members, &symbols)?;
    writer.flush()
}

/// A single sequential pack file holding member payloads back to back, built
/// as each object is produced: symbols are harvested from the in-memory bytes
/// at append time and object bytes go straight to the one file, so no per-item
/// `.o` file is ever created. Member names and symbol names live in two flat
/// byte buffers with `(offset, member)` / `(name_off, size)` index rows —
/// no `String` or `PathBuf` per item. Payloads carry no `ar` header in the
/// pack: whether a `//` string table is needed is only known once every
/// member name has been seen, so headers are written at finish, interleaved
/// with a bounded copy of each payload out of the pack. The finished archive
/// is byte-for-byte [`build_archive`]'s for the same members (mtime 0) and
/// symbols in append order. Dropping a pack without finishing removes it.
pub struct PackWriter {
    writer: Option<BufWriter<std::fs::File>>,
    path: std::path::PathBuf,
    names: Vec<u8>,
    members: Vec<(u32, u32)>,
    needs_strtab: bool,
    sym_names: Vec<u8>,
    syms: Vec<(u32, u32)>,
}

impl PackWriter {
    /// A pack file unique to this process and call, inside `dir` (created
    /// when missing) under a name carrying the crate `stem`.
    pub fn create_in(dir: &std::path::Path, stem: &str) -> std::io::Result<PackWriter> {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        std::fs::create_dir_all(dir)?;
        let nth = NEXT.fetch_add(1, Ordering::Relaxed);
        let safe: String = stem.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
        let path = dir.join(format!(".busty-pack-{safe}-{}-{nth}.tmp", std::process::id()));
        let file = std::fs::File::create(&path)?;
        Ok(PackWriter { writer: Some(BufWriter::with_capacity(64 * 1024, file)), path, names: Vec::new(), members: Vec::new(), needs_strtab: false, sym_names: Vec::new(), syms: Vec::new() })
    }

    pub fn path(&self) -> &std::path::Path { &self.path }

    pub fn member_count(&self) -> usize { self.members.len() }

    /// Harvest `bytes`' symbols in RAM and append the payload to the pack.
    pub fn append(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        let idx = self.members.len() as u32;
        for s in symbols_of(bytes) {
            self.syms.push((self.sym_names.len() as u32, idx));
            self.sym_names.extend_from_slice(s.as_bytes());
            self.sym_names.push(0);
        }
        if name.len() > 15 || name.contains(' ') { self.needs_strtab = true; }
        let name_off = self.names.len() as u32;
        self.names.extend_from_slice(name.as_bytes());
        self.names.extend_from_slice(b"/\n");
        self.writer.as_mut().expect("pack writer open").write_all(bytes)?;
        self.members.push((name_off, bytes.len() as u32));
        Ok(())
    }

    /// Close the pack and remove its file without writing an archive.
    pub fn discard(mut self) {
        if let Some(w) = self.writer.take() { drop(w); }
        let _ = std::fs::remove_file(&self.path);
    }

    /// Write the finished archive to `out`: magic, `/` index, `//` string
    /// table, then each member header + payload copied out of the pack.
    pub fn finish_into(mut self, out: &std::path::Path) -> std::io::Result<()> {
        if let Some(w) = self.writer.take() { let mut w = w; w.flush()?; }
        let mut pack = std::fs::File::open(&self.path)?;
        let mut writer = BufWriter::with_capacity(64 * 1024, std::fs::File::create(out)?);
        writer.write_all(b"!<arch>\n")?;
        if !self.syms.is_empty() {
            let index_data_len = 4 + 4 * self.syms.len() + self.sym_names.len();
            let mut off = 8usize + 60 + index_data_len + (index_data_len % 2);
            if self.needs_strtab { off += 60 + self.names.len() + (self.names.len() % 2); }
            let mut member_offsets: Vec<u32> = Vec::with_capacity(self.members.len());
            for &(_, size) in &self.members { member_offsets.push(off as u32); off += 60 + size as usize + (size as usize % 2); }
            writer.write_all(&header("/", index_data_len, 0))?;
            writer.write_all(&(self.syms.len() as u32).to_be_bytes())?;
            for &(_, mi) in &self.syms { writer.write_all(&member_offsets[mi as usize].to_be_bytes())?; }
            writer.write_all(&self.sym_names)?;
            if index_data_len % 2 == 1 { writer.write_all(b"\n")?; }
        }
        if self.needs_strtab {
            writer.write_all(&header("//", self.names.len(), 0))?;
            writer.write_all(&self.names)?;
            if self.names.len() % 2 == 1 { writer.write_all(b"\n")?; }
        }
        use std::io::Read as _;
        for (i, &(name_off, size)) in self.members.iter().enumerate() {
            let field = if self.needs_strtab {
                format!("/{name_off}")
            } else {
                let end = self.members.get(i + 1).map(|m| m.0 as usize).unwrap_or(self.names.len()) - 2;
                format!("{}/", std::str::from_utf8(&self.names[name_off as usize..end]).unwrap_or_default())
            };
            writer.write_all(&header(&field, size as usize, 0))?;
            std::io::copy(&mut std::io::Read::by_ref(&mut pack).take(size as u64), &mut writer)?;
            if size % 2 == 1 { writer.write_all(b"\n")?; }
        }
        writer.flush()?;
        drop(writer);
        drop(pack);
        let _ = std::fs::remove_file(&self.path);
        Ok(())
    }
}

impl Drop for PackWriter {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// [`symbols_of`] over a file, reading only what the symbol harvest needs:
/// the 64-byte ELF header, every section header, the `.symtab` and its
/// linked `.strtab`. Buffers are sized by those sections, never by the
/// object's `.text`.
fn symbols_of_file(path: &str) -> std::io::Result<Vec<String>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let mut ehdr = [0u8; 64];
    f.read_exact(&mut ehdr)?;
    if ehdr[0..4] != [0x7f, b'E', b'L', b'F'] { return Ok(Vec::new()); }
    let rd16 = |o: usize| u16::from_le_bytes([ehdr[o], ehdr[o + 1]]);
    let rd64 = |o: usize| u64::from_le_bytes(ehdr[o..o + 8].try_into().unwrap());
    let shoff = rd64(40) as usize;
    let shentsize = rd16(58) as usize;
    let shnum = rd16(60) as usize;
    if shoff == 0 || shentsize == 0 { return Ok(Vec::new()); }
    let mut shdrs = vec![0u8; shnum * shentsize];
    f.seek(SeekFrom::Start(shoff as u64))?;
    f.read_exact(&mut shdrs)?;
    let s32 = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let s64 = |b: &[u8], o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let mut out = Vec::new();
    for i in 0..shnum {
        let b = i * shentsize;
        if s32(&shdrs, b + 4) != 2 { continue; } // SHT_SYMTAB
        let link = s32(&shdrs, b + 40) as usize;
        let (soff, ssize, sent) = (
            s64(&shdrs, b + 24) as usize,
            s64(&shdrs, b + 32) as usize,
            s64(&shdrs, b + 56) as usize,
        );
        if sent == 0 || link >= shnum { continue; }
        let lb = link * shentsize;
        let (loff, lsize) = (s64(&shdrs, lb + 24) as usize, s64(&shdrs, lb + 32) as usize);
        let mut symtab = vec![0u8; ssize];
        f.seek(SeekFrom::Start(soff as u64))?;
        f.read_exact(&mut symtab)?;
        let mut strtab = vec![0u8; lsize];
        f.seek(SeekFrom::Start(loff as u64))?;
        f.read_exact(&mut strtab)?;
        for j in 0..ssize / sent {
            let s = j * sent;
            if s + 24 > symtab.len() { break; }
            let name_off = s32(&symtab, s) as usize;
            let bind = symtab[s + 4] >> 4;
            if bind == 0 { continue; }
            let shndx = u16::from_le_bytes([symtab[s + 6], symtab[s + 7]]);
            if shndx == 0 || name_off == 0 || name_off >= strtab.len() { continue; }
            let start = name_off;
            let end = strtab[start..].iter().position(|&c| c == 0).map(|p| start + p).unwrap_or(strtab.len());
            if let Ok(name) = std::str::from_utf8(&strtab[start..end]) {
                if !name.is_empty() { out.push(name.to_string()); }
            }
        }
    }
    Ok(out)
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
