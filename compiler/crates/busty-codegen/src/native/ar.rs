//! In-process GNU `ar` writer (`!<arch>\n`, `/` symbol index, BSD long names
//! avoided via SysV `//` string table). No `ar` subprocess for `.rlib`s.
use std::collections::BTreeMap;
use std::io::{BufReader, BufWriter, Write};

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
/// `.o` file is ever created. Payloads carry no `ar` header in the pack:
/// whether a `//` string table is needed is only known once every member name
/// has been seen, so headers are written at finish, interleaved with a bounded
/// copy of each payload out of the pack. The finished archive is byte-for-byte
/// [`build_archive`]'s for the same members (mtime 0) and symbols in append
/// order. Dropping a pack without finishing removes it.
///
/// **The names are not held in memory.** A finish needs three tables —
/// `names` (every member name, for the `//` table), `sym_names` and `syms`
/// (every symbol name and the member it belongs to, for the `/` index) — and
/// they are all known only at append time, which is why this used to be three
/// flat buffers growing with every object. For a crate that emits an object
/// per item that is 4.9 MB at `tier:100k` (42,353 members, 116 MB of archive),
/// resident from the first item to the link and therefore at the item pass's
/// peak. Instead each append writes a record beside the payload — the member's
/// name, its symbol count, its payload length and its symbols, NUL-terminated —
/// to a scratch stream that `finish_into` appends to the pack itself, and the
/// tables are read back out of the pack in one sequential pass each. What stays
/// resident is a member *count*, the three totals the index size is computed
/// from, and two reusable buffers: the per-member offset table this used to hold
/// is derived in `finish_into` from the records, where it is needed for the
/// length of one pass rather than for the length of the compile.
pub struct PackWriter {
    writer: Option<BufWriter<std::fs::File>>,
    /// The record stream: one temp file beside the pack while the pass runs,
    /// appended to the pack and removed by `finish_into`.
    meta: Option<BufWriter<std::fs::File>>,
    path: std::path::PathBuf,
    meta_path: std::path::PathBuf,
    /// How many members have been appended. Their payload offsets and lengths
    /// are not kept here: each member's length is in its record, and
    /// `finish_into` derives the offsets from those in one pass.
    count: u32,
    /// Where the next payload goes, which is also where the records start.
    payload_len: u64,
    /// `Σ(name length + 2)` over the members: the size of the `//` table.
    names_total: u64,
    /// The symbols the `/` index holds, and the bytes their names take in it.
    sym_total: u32,
    sym_bytes_total: u64,
    needs_strtab: bool,
    /// One record under construction, reused.
    record: Vec<u8>,
}

/// One record's header: total length, name length, symbol count, payload length.
/// The name and the NUL-terminated symbols follow.
const RECORD_HEADER: usize = 16;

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
        let meta_path = dir.join(format!(".busty-pack-{safe}-{}-{nth}.records.tmp", std::process::id()));
        let meta = std::fs::File::create(&meta_path)?;
        Ok(PackWriter {
            writer: Some(BufWriter::with_capacity(64 * 1024, file)),
            meta: Some(BufWriter::with_capacity(64 * 1024, meta)),
            path,
            meta_path,
            count: 0,
            payload_len: 0,
            names_total: 0,
            sym_total: 0,
            sym_bytes_total: 0,
            needs_strtab: false,
            record: Vec::new(),
        })
    }

    pub fn path(&self) -> &std::path::Path { &self.path }

    pub fn member_count(&self) -> usize { self.count as usize }

    /// Harvest `bytes`' symbols, write this member's record and append the
    /// payload to the pack. The record carries the name and the symbols, so the
    /// finish can rebuild the index from the pack instead of from three buffers
    /// that would grow with every object.
    pub fn append(&mut self, name: &str, bytes: &[u8]) -> std::io::Result<()> {
        let symbols = symbols_of(bytes);
        let symbols_len: usize = symbols.iter().map(|symbol| symbol.len() + 1).sum();
        let record_len = RECORD_HEADER + name.len() + symbols_len;
        self.record.clear();
        self.record.extend_from_slice(&(record_len as u32).to_le_bytes());
        self.record.extend_from_slice(&(name.len() as u32).to_le_bytes());
        self.record.extend_from_slice(&(symbols.len() as u32).to_le_bytes());
        self.record.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        self.record.extend_from_slice(name.as_bytes());
        for symbol in &symbols {
            self.record.extend_from_slice(symbol.as_bytes());
            self.record.push(0);
        }
        self.meta.as_mut().expect("pack records open").write_all(&self.record)?;
        if name.len() > 15 || name.contains(' ') { self.needs_strtab = true; }
        self.names_total += name.len() as u64 + 2;
        self.sym_total += symbols.len() as u32;
        self.sym_bytes_total += symbols_len as u64;
        self.count += 1;
        self.payload_len += bytes.len() as u64;
        self.writer.as_mut().expect("pack writer open").write_all(bytes)
    }

    /// Close the pack and remove its files without writing an archive.
    pub fn discard(mut self) {
        if let Some(w) = self.writer.take() { drop(w); }
        if let Some(m) = self.meta.take() { drop(m); }
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(&self.meta_path);
    }

    /// Write the finished archive to `out`: magic, `/` index, `//` string
    /// table, then each member header + payload copied out of the pack.
    ///
    /// The record stream is appended to the pack first, so the pack is still the
    /// one artifact this run leaves behind, and then each table the archive is
    /// written from is read out of it in one sequential pass: the index's member
    /// offsets, the index's symbol names, the `//` table, and the member headers
    /// beside the payload copy. The sizes those tables are laid out by come from
    /// the three running totals [`PackWriter::append`] kept, so no pass reads
    /// anything twice to learn how long it is.
    pub fn finish_into(mut self, out: &std::path::Path) -> std::io::Result<()> {
        if let Some(w) = self.writer.take() { let mut w = w; w.flush()?; }
        if let Some(m) = self.meta.take() { let mut m = m; m.flush()?; }
        let records_at = self.payload_len;
        {
            let mut pack = std::fs::OpenOptions::new().append(true).open(&self.path)?;
            let mut records = std::fs::File::open(&self.meta_path)?;
            std::io::copy(&mut records, &mut pack)?;
        }
        let _ = std::fs::remove_file(&self.meta_path);

        let mut writer = BufWriter::with_capacity(64 * 1024, std::fs::File::create(out)?);
        writer.write_all(b"!<arch>\n")?;
        let has_index = self.sym_total > 0;
        let index_data_len = if has_index { 4 + 4 * self.sym_total as u64 + self.sym_bytes_total } else { 0 };
        // Where each member's header lands, which depends on the index and the
        // string table but on nothing else: both are sized from the totals.
        let mut off = 8u64;
        if has_index { off += 60 + index_data_len + index_data_len % 2; }
        if self.needs_strtab { off += 60 + self.names_total + self.names_total % 2; }
        let count = self.count as usize;
        // The offsets are derived here, from the records, rather than kept for the
        // length of the compile: `off` accumulates exactly what each member's header
        // and payload take, and the length is one record read apiece.
        let mut member_offsets: Vec<u32> = Vec::with_capacity(count);
        {
            let mut read = Records::open(&self.path, records_at)?;
            let mut record = Vec::new();
            for _ in 0..count {
                let Some(view) = read.next(&mut record)? else { break };
                member_offsets.push(off as u32);
                let size = view.payload_len as u64;
                off += 60 + size + (size % 2);
            }
        }
        if has_index {
            writer.write_all(&header("/", index_data_len as usize, 0))?;
            writer.write_all(&(self.sym_total).to_be_bytes())?;
            let mut read = Records::open(&self.path, records_at)?;
            let mut record = Vec::new();
            for offset in &member_offsets {
                let Some(view) = read.next(&mut record)? else { break };
                for _ in 0..view.symbols {
                    writer.write_all(&offset.to_be_bytes())?;
                }
            }
            let mut read = Records::open(&self.path, records_at)?;
            for _ in 0..count {
                let Some(view) = read.next(&mut record)? else { break };
                for symbol in view.symbol_names() {
                    writer.write_all(symbol)?;
                    writer.write_all(&[0])?;
                }
            }
            if index_data_len % 2 == 1 { writer.write_all(b"\n")?; }
        }
        if self.needs_strtab {
            writer.write_all(&header("//", self.names_total as usize, 0))?;
            let mut read = Records::open(&self.path, records_at)?;
            let mut record = Vec::new();
            for _ in 0..count {
                let Some(view) = read.next(&mut record)? else { break };
                writer.write_all(view.name())?;
                writer.write_all(b"/\n")?;
            }
            if self.names_total % 2 == 1 { writer.write_all(b"\n")?; }
        }
        // Member headers and payloads. The payloads are contiguous from offset
        // zero, so this copies them in one forward pass while a second cursor
        // reads the records that name them. The copy is a buffered loop rather
        // than `io::copy` per member: at `tier:100k` these are 42,353 members of
        // 2.7 kB each, and `io::copy` asks the filesystem what both ends are
        // before every one of them — two `statx` and a `copy_file_range` apiece,
        // 130,000 syscalls and 0.6 s to move an rlib that `cp` moves in 0.2.
        let mut payload = std::fs::File::open(&self.path)?;
        let mut read = Records::open(&self.path, records_at)?;
        let mut record = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        let mut name_off = 0usize;
        for _ in 0..count {
            let Some(view) = read.next(&mut record)? else { break };
            let size = view.payload_len as u64;
            let field = match self.needs_strtab {
                true => format!("/{name_off}"),
                false => format!("{}/", std::str::from_utf8(view.name()).unwrap_or_default()),
            };
            name_off += view.name().len() + 2;
            writer.write_all(&header(&field, size as usize, 0))?;
            let mut left = size;
            while left > 0 {
                let want = (left.min(chunk.len() as u64)) as usize;
                let got = std::io::Read::read(&mut payload, &mut chunk[..want])?;
                if got == 0 { break; }
                writer.write_all(&chunk[..got])?;
                left -= got as u64;
            }
            if size % 2 == 1 { writer.write_all(b"\n")?; }
        }
        writer.flush()?;
        drop(writer);
        drop(payload);
        let _ = std::fs::remove_file(&self.path);
        Ok(())
    }
}

/// A cursor over the record stream at the end of a pack: the length, name and
/// symbols of one member at a time, read into one reused buffer.
struct Records {
    file: BufReader<std::fs::File>,
}

impl Records {
    fn open(path: &std::path::Path, at: u64) -> std::io::Result<Records> {
        use std::io::Seek as _;
        let mut file = std::fs::File::open(path)?;
        file.seek(std::io::SeekFrom::Start(at))?;
        Ok(Records { file: BufReader::with_capacity(64 * 1024, file) })
    }

    /// The next record, read whole into `buf`. `None` at the end of the stream.
    fn next<'a>(&mut self, buf: &'a mut Vec<u8>) -> std::io::Result<Option<RecordView<'a>>> {
        use std::io::Read as _;
        buf.clear();
        buf.resize(RECORD_HEADER, 0);
        if let Err(e) = self.file.read_exact(buf) { return match e.kind() { std::io::ErrorKind::UnexpectedEof => Ok(None), _ => Err(e) }; }
        let record_len = u32::from_le_bytes(buf[0..4].try_into().unwrap()) as usize;
        let name_len = u32::from_le_bytes(buf[4..8].try_into().unwrap()) as usize;
        let symbols = u32::from_le_bytes(buf[8..12].try_into().unwrap());
        let payload_len = u32::from_le_bytes(buf[12..16].try_into().unwrap());
        if record_len < RECORD_HEADER + name_len { return Ok(None); }
        buf.resize(record_len, 0);
        self.file.read_exact(&mut buf[RECORD_HEADER..])?;
        Ok(Some(RecordView { bytes: buf, name_len, symbols, payload_len }))
    }
}

/// One record's slices: its member name and its NUL-terminated symbols.
struct RecordView<'a> {
    bytes: &'a [u8],
    name_len: usize,
    symbols: u32,
    /// How many bytes this member's payload takes in the pack.
    payload_len: u32,
}

impl<'a> RecordView<'a> {
    fn name(&self) -> &'a [u8] {
        &self.bytes[RECORD_HEADER..RECORD_HEADER + self.name_len]
    }

    fn symbol_names(&self) -> impl Iterator<Item = &'a [u8]> {
        let rest = &self.bytes[RECORD_HEADER + self.name_len..];
        rest.split(|&byte| byte == 0).filter(|name| !name.is_empty())
    }
}

impl Drop for PackWriter {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let _ = std::fs::remove_file(&self.meta_path);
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
