//! The query half of an ingest+query process.
//!
//! A peak measured over an ingest alone is the peak of a builder, not of the
//! workload the store exists for. This pass is the lookup a downstream crate
//! does against a finished store: resolve every definition by its path hash,
//! read its name back through the string buffer, then walk every HIR row and
//! ask the file table whether its span fits. It keeps nothing it allocates, so
//! what it costs is the traversal and not a second copy of the store.

use crate::store::Store;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lookups {
    /// Definitions the pass tried to resolve.
    pub defs: u64,
    /// Definitions whose path-hash lookup returned a row carrying that hash.
    pub def_hits: u64,
    /// Names read back out of the string buffer.
    pub strings: u64,
    /// HIR rows whose span the file table says fits inside its file.
    pub spans_in_file: u64,
    /// HIR rows whose span does not fit, which is a broken store and not a
    /// query cost: the pinned test is that this reads zero.
    pub spans_out_of_file: u64,
    /// UTF-8 bytes read back through the string buffer.
    pub bytes_read: u64,
}

impl Lookups {
    pub fn def_hit_rate(&self) -> f64 {
        if self.defs == 0 {
            return 0.0;
        }
        self.def_hits as f64 / self.defs as f64
    }

    pub fn to_json(&self) -> String {
        format!(
            "{{\"defs\":{},\"def_hits\":{},\"def_hit_rate\":{:.4},\"strings\":{},\
             \"spans_in_file\":{},\"spans_out_of_file\":{},\"bytes_read\":{}}}",
            self.defs,
            self.def_hits,
            self.def_hit_rate(),
            self.strings,
            self.spans_in_file,
            self.spans_out_of_file,
            self.bytes_read
        )
    }
}

/// Resolve every definition, read every name, and bound every span.
pub fn run(store: &Store) -> Lookups {
    let mut out = Lookups::default();
    for (_, def) in store.def_nodes() {
        out.defs += 1;
        if let Some(found) = store.lookup_def(def.path_hash) {
            // The index has to return a row that carries this hash, not a
            // neighbour the probe path happened to land on.
            if store.def(found).path_hash == def.path_hash {
                out.def_hits += 1;
            }
        }
        let name = store.string(def.name);
        out.strings += 1;
        out.bytes_read += name.len() as u64;
    }
    for (_, node) in store.hir_nodes() {
        if node.span.end() <= store.file_len(node.span.file_id()) {
            out.spans_in_file += 1;
        } else {
            out.spans_out_of_file += 1;
        }
    }
    out
}

/// Append a query row to a report object, so `flat_ingest` still prints one
/// object with every key the driver reads at the top level.
pub fn splice(report_json: &str, lookups: &Lookups) -> String {
    let body = report_json.trim_end();
    match body.strip_suffix('}') {
        Some(head) if head.len() > 1 => format!("{head},\"query\":{}}}", lookups.to_json()),
        _ => report_json.to_string(),
    }
}
