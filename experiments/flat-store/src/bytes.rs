/// Bytes held by one arena, counted without an allocator profiler.
///
/// `len_bytes` is the payload of live entries; `capacity_bytes` is what the
/// process is actually holding (the vector's capacity), so this is the number to
/// read after a truncation; `ever_allocated_bytes` is cumulative and never
/// decreases, so it answers "how much would this arena hand out across a whole
/// compilation" even after every phase rolled back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArenaStats {
    pub entries: usize,
    pub len_bytes: usize,
    pub capacity_bytes: usize,
    pub ever_allocated_bytes: usize,
}

impl ArenaStats {
    pub const ZERO: Self = Self {
        entries: 0,
        len_bytes: 0,
        capacity_bytes: 0,
        ever_allocated_bytes: 0,
    };

    pub fn add(&mut self, other: Self) {
        self.entries += other.entries;
        self.len_bytes += other.len_bytes;
        self.capacity_bytes += other.capacity_bytes;
        self.ever_allocated_bytes += other.ever_allocated_bytes;
    }

    pub fn sum<'a>(stats: impl IntoIterator<Item = &'a ArenaStats>) -> Self {
        let mut total = Self::ZERO;
        for stat in stats {
            total.add(*stat);
        }
        total
    }
}

/// Bytes held by one hash side table.
///
/// The estimate counts the key and value slots the table reserves, which is the
/// part that scales with entry count. It excludes the table's control bytes and
/// its per-allocation header, so it is a slight undercount; the README says so
/// and the byte-per-entry table reports it beside the arena slots rather than
/// folded into them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InternerStats {
    pub entries: usize,
    pub capacity: usize,
    pub estimate_bytes: usize,
}

impl InternerStats {
    pub fn estimate(entries: usize, capacity: usize, key_bytes: usize, value_bytes: usize) -> Self {
        Self {
            entries,
            capacity,
            estimate_bytes: capacity.saturating_mul(key_bytes + value_bytes),
        }
    }

    pub fn add(&mut self, other: Self) {
        self.entries += other.entries;
        self.capacity += other.capacity;
        self.estimate_bytes += other.estimate_bytes;
    }
}

/// Every table that maps a structural key to an id, one field per table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InternerBytes {
    pub types: InternerStats,
    pub args: InternerStats,
    pub preds: InternerStats,
    pub defs: InternerStats,
    pub sigs: InternerStats,
    pub strings: InternerStats,
}

impl InternerBytes {
    pub fn total(&self) -> InternerStats {
        let mut total = InternerStats::default();
        for table in [
            self.types,
            self.args,
            self.preds,
            self.defs,
            self.sigs,
            self.strings,
        ] {
            total.add(table);
        }
        total
    }

    pub fn parts(&self) -> [(&'static str, InternerStats); 6] {
        [
            ("types", self.types),
            ("args", self.args),
            ("preds", self.preds),
            ("defs", self.defs),
            ("sigs", self.sigs),
            ("strings", self.strings),
        ]
    }
}

/// A snapshot of one store's byte counters, all plain data.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoreBytes {
    pub types: ArenaStats,
    pub arg_slices: ArenaStats,
    pub arg_elems: ArenaStats,
    pub preds: ArenaStats,
    pub impls: ArenaStats,
    pub defs: ArenaStats,
    pub sigs: ArenaStats,
    pub hir: ArenaStats,
    pub bodies: ArenaStats,
    pub stmts: ArenaStats,
    pub locals: ArenaStats,
    pub scopes: ArenaStats,
    pub files: ArenaStats,
    pub strings: ArenaStats,
    pub interners: InternerBytes,
}

impl StoreBytes {
    pub fn arenas(&self) -> [(&'static str, ArenaStats); 14] {
        [
            ("types", self.types),
            ("arg_slices", self.arg_slices),
            ("arg_elems", self.arg_elems),
            ("preds", self.preds),
            ("impls", self.impls),
            ("defs", self.defs),
            ("sigs", self.sigs),
            ("hir", self.hir),
            ("bodies", self.bodies),
            ("stmts", self.stmts),
            ("locals", self.locals),
            ("scopes", self.scopes),
            ("files", self.files),
            ("strings", self.strings),
        ]
    }

    pub fn arena_total(&self) -> ArenaStats {
        ArenaStats::sum(self.arenas().iter().map(|(_, stats)| stats))
    }

    /// Reserved bytes: arena capacities plus the interner table estimate. This
    /// is what the model *reserves*, which is above what it holds: the payload
    /// is [`StoreBytes::len_bytes`].
    pub fn reserved_bytes(&self) -> usize {
        self.arena_total().capacity_bytes + self.interners.total().estimate_bytes
    }

    /// Payload bytes of live entries, which is the sum the `size_of` test checks.
    pub fn len_bytes(&self) -> usize {
        self.arena_total().len_bytes
    }
}
