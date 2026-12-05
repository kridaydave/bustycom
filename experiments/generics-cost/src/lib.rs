//! One algorithm per shape, three dispatch mechanisms.
//!
//! Shape `collect`: a generic collection pipeline (push, iterate, transform, compare).
//! Shape `codec`:   a trait-heavy serialisation path (per-item encode into a String).
//!
//! `mono` is monomorphised generics: a type parameter known at compile time, static
//! dispatch, every operation inlined into the loop. `dyn` is `&dyn Trait` behind a
//! vtable. `dict` is a manual dictionary: a struct of function pointers passed as a
//! value.
//!
//! Each shape's loop body is a single macro expansion used by all three variants, so
//! the variants cannot drift apart: identical storage, iteration order and arithmetic,
//! and only how the three operations are reached differs.

use std::cmp::Ordering;
use std::hint::black_box;

#[inline(always)]
pub fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = x;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[derive(Clone, Copy)]
pub struct Rec {
    pub a: u64,
    pub b: u64,
}

// ---------------------------------------------------------------- shape: collect

pub mod collect {
    use super::*;

    pub const WIN: usize = 64;

    pub trait Kind {
        fn mix(&self, acc: u64, x: u64) -> u64;
        fn weigh(&self, r: Rec) -> u64;
        fn order(&self, x: Rec, y: Rec) -> Ordering;
    }

    pub fn sum_mix(acc: u64, x: u64) -> u64 {
        acc.wrapping_add(x)
    }
    pub fn sum_weigh(r: Rec) -> u64 {
        r.a.wrapping_add(r.b)
    }
    pub fn sum_order(x: Rec, y: Rec) -> Ordering {
        sum_weigh(x).cmp(&sum_weigh(y))
    }

    pub fn xor_mix(acc: u64, x: u64) -> u64 {
        acc ^ x.rotate_left(7)
    }
    pub fn xor_weigh(r: Rec) -> u64 {
        r.a ^ r.b
    }
    pub fn xor_order(x: Rec, y: Rec) -> Ordering {
        xor_weigh(x).cmp(&xor_weigh(y))
    }

    pub fn fp_mix(acc: u64, x: u64) -> u64 {
        acc.wrapping_mul(31).wrapping_add(splitmix(x) & 0xFFFF)
    }
    pub fn fp_weigh(r: Rec) -> u64 {
        splitmix(r.a.wrapping_add(r.b)) & 0xFFFF_FFFF
    }
    pub fn fp_order(x: Rec, y: Rec) -> Ordering {
        fp_weigh(x).cmp(&fp_weigh(y))
    }

    pub fn rot_mix(acc: u64, x: u64) -> u64 {
        acc.rotate_left(1) ^ (x >> 3)
    }
    pub fn rot_weigh(r: Rec) -> u64 {
        r.a.wrapping_mul(0x9E37_79B9).wrapping_add(r.b)
    }
    pub fn rot_order(x: Rec, y: Rec) -> Ordering {
        rot_weigh(x).cmp(&rot_weigh(y))
    }

    // One source of truth per kind: the trait impls and the dictionary entries both
    // call these free functions.
    pub struct SumKind;
    pub struct XorKind;
    pub struct FpKind;
    pub struct RotKind;

    impl Kind for SumKind {
        fn mix(&self, acc: u64, x: u64) -> u64 {
            sum_mix(acc, x)
        }
        fn weigh(&self, r: Rec) -> u64 {
            sum_weigh(r)
        }
        fn order(&self, x: Rec, y: Rec) -> Ordering {
            sum_order(x, y)
        }
    }
    impl Kind for XorKind {
        fn mix(&self, acc: u64, x: u64) -> u64 {
            xor_mix(acc, x)
        }
        fn weigh(&self, r: Rec) -> u64 {
            xor_weigh(r)
        }
        fn order(&self, x: Rec, y: Rec) -> Ordering {
            xor_order(x, y)
        }
    }
    impl Kind for FpKind {
        fn mix(&self, acc: u64, x: u64) -> u64 {
            fp_mix(acc, x)
        }
        fn weigh(&self, r: Rec) -> u64 {
            fp_weigh(r)
        }
        fn order(&self, x: Rec, y: Rec) -> Ordering {
            fp_order(x, y)
        }
    }
    impl Kind for RotKind {
        fn mix(&self, acc: u64, x: u64) -> u64 {
            rot_mix(acc, x)
        }
        fn weigh(&self, r: Rec) -> u64 {
            rot_weigh(r)
        }
        fn order(&self, x: Rec, y: Rec) -> Ordering {
            rot_order(x, y)
        }
    }

    pub struct Ops {
        pub mix: fn(u64, u64) -> u64,
        pub weigh: fn(Rec) -> u64,
        pub order: fn(Rec, Rec) -> Ordering,
    }

    pub static SUM_OPS: Ops = Ops {
        mix: sum_mix,
        weigh: sum_weigh,
        order: sum_order,
    };
    pub static XOR_OPS: Ops = Ops {
        mix: xor_mix,
        weigh: xor_weigh,
        order: xor_order,
    };
    pub static FP_OPS: Ops = Ops {
        mix: fp_mix,
        weigh: fp_weigh,
        order: fp_order,
    };
    pub static ROT_OPS: Ops = Ops {
        mix: rot_mix,
        weigh: rot_weigh,
        order: rot_order,
    };

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Variant {
        Mono,
        Dyn,
        Dict,
        /// Static dispatch, but the operations are `#[inline(never)]`: the target is
        /// known at compile time and not inlined. Separates the cost of the call
        /// boundary from the cost of the indirection.
        NoInline,
    }

    pub const VARIANTS: [Variant; 4] = [
        Variant::Mono,
        Variant::Dyn,
        Variant::Dict,
        Variant::NoInline,
    ];

    impl Variant {
        pub fn name(self) -> &'static str {
            match self {
                Variant::Mono => "mono",
                Variant::Dyn => "dyn",
                Variant::Dict => "dict",
                Variant::NoInline => "noinline",
            }
        }
    }

    #[inline(never)]
    pub fn ni_mix(acc: u64, x: u64) -> u64 {
        sum_mix(acc, x)
    }
    #[inline(never)]
    pub fn ni_weigh(r: Rec) -> u64 {
        sum_weigh(r)
    }
    #[inline(never)]
    pub fn ni_order(x: Rec, y: Rec) -> Ordering {
        sum_order(x, y)
    }

    pub static NI_OPS: Ops = Ops {
        mix: ni_mix,
        weigh: ni_weigh,
        order: ni_order,
    };

    /// Kind selection the optimiser cannot fold: the concrete type comes from a
    /// value behind a call it may not see through.
    #[inline(never)]
    pub fn kind_dyn(i: usize) -> &'static dyn Kind {
        match i % 4 {
            0 => &SumKind,
            1 => &XorKind,
            2 => &FpKind,
            _ => &RotKind,
        }
    }

    #[inline(never)]
    pub fn kind_dict(i: usize) -> &'static Ops {
        match i % 4 {
            0 => &SUM_OPS,
            1 => &XOR_OPS,
            2 => &FP_OPS,
            _ => &ROT_OPS,
        }
    }

    /// Shared input for the `proc` phase: deterministic, built once per process.
    pub fn build(n: usize, seed: u64) -> Vec<Rec> {
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            let a = splitmix(i as u64 ^ seed);
            let b = splitmix(a);
            v.push(Rec { a, b });
        }
        v
    }

    /// `full`: push into a growing Vec, then transform in place, weight, and compare
    /// into a bounded window. One body, three call conventions.
    macro_rules! pipeline_full {
        ($mix:expr, $weigh:expr, $order:expr, $n:expr) => {{
            let n: usize = $n;
            let mix = $mix;
            let weigh = $weigh;
            let order = $order;

            let mut items: Vec<Rec> = Vec::with_capacity(n);
            let mut acc = 0u64;
            for i in 0..n {
                let a = splitmix(i as u64);
                let b = splitmix(a);
                acc = mix(acc, a ^ b);
                items.push(Rec { a, b });
            }

            let mut win = [Rec { a: u64::MAX, b: u64::MAX }; WIN];
            let mut filled = 0usize;
            for i in 1..items.len() {
                let prev = items[i - 1];
                let cur = Rec {
                    a: mix(items[i].a, prev.a),
                    b: items[i].b,
                };
                items[i] = cur;

                let w = weigh(cur);
                if w & 7 == 0 {
                    acc = acc.wrapping_add(w);
                }

                if filled == WIN && order(cur, win[WIN - 1]) != Ordering::Greater {
                    continue;
                }
                let mut j = if filled < WIN { filled } else { WIN - 1 };
                if filled < WIN {
                    filled += 1;
                }
                while j > 0 && order(cur, win[j - 1]) == Ordering::Greater {
                    win[j] = win[j - 1];
                    j -= 1;
                }
                win[j] = cur;
            }

            acc ^ (order(win[0], win[WIN - 1]) as u64) ^ items[0].a ^ items[n - 1].b
        }};
    }

    /// `proc`: the same transform, weight and compare over a prebuilt slice, so the
    /// measurement is dispatch and nothing else — no allocation, no growth.
    macro_rules! pipeline_proc {
        ($mix:expr, $weigh:expr, $order:expr, $items:expr) => {{
            let items: &[Rec] = $items;
            let mix = $mix;
            let weigh = $weigh;
            let order = $order;

            let mut win = [Rec { a: u64::MAX, b: u64::MAX }; WIN];
            let mut filled = 0usize;
            let mut acc = 0u64;
            let mut prev = items[0];
            for i in 1..items.len() {
                let cur = Rec {
                    a: mix(items[i].a, prev.a),
                    b: items[i].b,
                };
                prev = cur;

                let w = weigh(cur);
                if w & 7 == 0 {
                    acc = acc.wrapping_add(w);
                }

                if filled == WIN && order(cur, win[WIN - 1]) != Ordering::Greater {
                    continue;
                }
                let mut j = if filled < WIN { filled } else { WIN - 1 };
                if filled < WIN {
                    filled += 1;
                }
                while j > 0 && order(cur, win[j - 1]) == Ordering::Greater {
                    win[j] = win[j - 1];
                    j -= 1;
                }
                win[j] = cur;
            }

            acc ^ (order(win[0], win[WIN - 1]) as u64) ^ prev.a ^ items[items.len() - 1].b
        }};
    }

    #[inline(never)]
    pub fn full_mono<K: Kind>(kind: &K, n: usize) -> u64 {
        black_box(pipeline_full!(
            (|a: u64, b: u64| kind.mix(a, b)),
            (|r: Rec| kind.weigh(r)),
            (|x: Rec, y: Rec| kind.order(x, y)),
            n
        ))
    }

    #[inline(never)]
    pub fn full_dyn(k: &dyn Kind, n: usize) -> u64 {
        black_box(pipeline_full!(
            (|a: u64, b: u64| k.mix(a, b)),
            (|r: Rec| k.weigh(r)),
            (|x: Rec, y: Rec| k.order(x, y)),
            n
        ))
    }

    #[inline(never)]
    pub fn full_dict(ops: &Ops, n: usize) -> u64 {
        black_box(pipeline_full!(
            (|a: u64, b: u64| (ops.mix)(a, b)),
            (|r: Rec| (ops.weigh)(r)),
            (|x: Rec, y: Rec| (ops.order)(x, y)),
            n
        ))
    }

    #[inline(never)]
    pub fn proc_mono<K: Kind>(kind: &K, items: &[Rec]) -> u64 {
        black_box(pipeline_proc!(
            (|a: u64, b: u64| kind.mix(a, b)),
            (|r: Rec| kind.weigh(r)),
            (|x: Rec, y: Rec| kind.order(x, y)),
            items
        ))
    }

    #[inline(never)]
    pub fn proc_dyn(k: &dyn Kind, items: &[Rec]) -> u64 {
        black_box(pipeline_proc!(
            (|a: u64, b: u64| k.mix(a, b)),
            (|r: Rec| k.weigh(r)),
            (|x: Rec, y: Rec| k.order(x, y)),
            items
        ))
    }

    #[inline(never)]
    pub fn proc_dict(ops: &Ops, items: &[Rec]) -> u64 {
        black_box(pipeline_proc!(
            (|a: u64, b: u64| (ops.mix)(a, b)),
            (|r: Rec| (ops.weigh)(r)),
            (|x: Rec, y: Rec| (ops.order)(x, y)),
            items
        ))
    }

    #[inline(never)]
    pub fn proc_noinline(items: &[Rec]) -> u64 {
        black_box(pipeline_proc!(
            (|a: u64, b: u64| ni_mix(a, b)),
            (|r: Rec| ni_weigh(r)),
            (|x: Rec, y: Rec| ni_order(x, y)),
            items
        ))
    }

    #[inline(never)]
    pub fn full_noinline(n: usize) -> u64 {
        black_box(pipeline_full!(
            (|a: u64, b: u64| ni_mix(a, b)),
            (|r: Rec| ni_weigh(r)),
            (|x: Rec, y: Rec| ni_order(x, y)),
            n
        ))
    }

    /// Entry point the driver times, so the variant choice happens once per call
    /// outside the loop.
    #[inline(never)]
    pub fn full(variant: Variant, kind: usize, n: usize) -> u64 {
        match variant {
            Variant::Mono => match kind % 4 {
                0 => full_mono(&SumKind, n),
                1 => full_mono(&XorKind, n),
                2 => full_mono(&FpKind, n),
                _ => full_mono(&RotKind, n),
            },
            Variant::Dyn => full_dyn(kind_dyn(kind), n),
            Variant::Dict => full_dict(kind_dict(kind), n),
            Variant::NoInline => full_noinline(n),
        }
    }

    #[inline(never)]
    pub fn proc(variant: Variant, kind: usize, items: &[Rec]) -> u64 {
        match variant {
            Variant::Mono => match kind % 4 {
                0 => proc_mono(&SumKind, items),
                1 => proc_mono(&XorKind, items),
                2 => proc_mono(&FpKind, items),
                _ => proc_mono(&RotKind, items),
            },
            Variant::Dyn => proc_dyn(kind_dyn(kind), items),
            Variant::Dict => proc_dict(kind_dict(kind), items),
            Variant::NoInline => proc_noinline(items),
        }
    }
}

// ------------------------------------------------------------------ shape: codec

pub mod codec {
    use super::*;

    #[derive(Clone, Copy)]
    pub struct N1 {
        pub x: u64,
    }
    #[derive(Clone, Copy)]
    pub struct N2 {
        pub x: u64,
        pub y: u64,
    }
    #[derive(Clone, Copy)]
    pub struct N3 {
        pub x: u64,
        pub y: u64,
        pub z: u64,
    }
    #[derive(Clone, Copy)]
    pub struct N4 {
        pub x: u64,
        pub y: u64,
        pub z: u64,
        pub w: u64,
    }

    pub trait Encode {
        fn encode(&self, out: &mut String);
    }

    #[inline(always)]
    fn push_dec(out: &mut String, mut v: u64) {
        let mut buf = [0u8; 20];
        let mut i = buf.len();
        if v == 0 {
            out.push('0');
            return;
        }
        while v > 0 {
            i -= 1;
            buf[i] = b'0' + (v % 10) as u8;
            v /= 10;
        }
        out.push_str(std::str::from_utf8(&buf[i..]).unwrap());
    }

    impl Encode for N1 {
        fn encode(&self, out: &mut String) {
            out.push_str("n1:");
            push_dec(out, self.x);
            out.push(';');
        }
    }
    impl Encode for N2 {
        fn encode(&self, out: &mut String) {
            out.push_str("n2:");
            push_dec(out, self.x);
            out.push('/');
            push_dec(out, self.y);
            out.push(';');
        }
    }
    impl Encode for N3 {
        fn encode(&self, out: &mut String) {
            out.push_str("n3:");
            push_dec(out, self.x);
            out.push('/');
            push_dec(out, self.y);
            out.push('/');
            push_dec(out, self.z);
            out.push(';');
        }
    }
    impl Encode for N4 {
        fn encode(&self, out: &mut String) {
            out.push_str("n4:");
            push_dec(out, self.x);
            out.push('/');
            push_dec(out, self.y);
            out.push('/');
            push_dec(out, self.z);
            out.push('/');
            push_dec(out, self.w);
            out.push(';');
        }
    }

    /// The tagged record a dictionary codec iterates: one type, one descriptor table.
    #[derive(Clone, Copy)]
    pub enum Item {
        A(N1),
        B(N2),
        C(N3),
        D(N4),
    }

    pub struct EncodeOps {
        pub encode: fn(&Item, &mut String),
    }

    fn enc_a(it: &Item, out: &mut String) {
        if let Item::A(v) = it {
            v.encode(out)
        }
    }
    fn enc_b(it: &Item, out: &mut String) {
        if let Item::B(v) = it {
            v.encode(out)
        }
    }
    fn enc_c(it: &Item, out: &mut String) {
        if let Item::C(v) = it {
            v.encode(out)
        }
    }
    fn enc_d(it: &Item, out: &mut String) {
        if let Item::D(v) = it {
            v.encode(out)
        }
    }

    pub static ENCODE_OPS: [EncodeOps; 4] = [
        EncodeOps { encode: enc_a },
        EncodeOps { encode: enc_b },
        EncodeOps { encode: enc_c },
        EncodeOps { encode: enc_d },
    ];

    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Variant {
        Mono,
        Dyn,
        Dict,
    }

    pub const VARIANTS: [Variant; 3] = [Variant::Mono, Variant::Dyn, Variant::Dict];

    impl Variant {
        pub fn name(self) -> &'static str {
            match self {
                Variant::Mono => "mono",
                Variant::Dyn => "dyn",
                Variant::Dict => "dict",
            }
        }
    }

    /// Deterministic input: `per` items of each of the four shapes.
    pub fn make(per: usize) -> (Vec<N1>, Vec<N2>, Vec<N3>, Vec<N4>) {
        let mut a = Vec::with_capacity(per);
        let mut b = Vec::with_capacity(per);
        let mut c = Vec::with_capacity(per);
        let mut d = Vec::with_capacity(per);
        for i in 0..per {
            let x = splitmix(i as u64);
            let y = splitmix(x);
            let z = splitmix(y);
            let w = splitmix(z);
            a.push(N1 { x });
            b.push(N2 { x, y });
            c.push(N3 { x, y, z });
            d.push(N4 { x, y, z, w });
        }
        (a, b, c, d)
    }

    /// The prepared inputs each variant iterates: built once, outside every timed
    /// call, so the difference between variants is dispatch and container layout only.
    pub struct Prepared {
        pub a: Vec<N1>,
        pub b: Vec<N2>,
        pub c: Vec<N3>,
        pub d: Vec<N4>,
        pub items: Vec<Item>,
        pub count: usize,
    }

    pub fn prepare(per: usize) -> Prepared {
        let (a, b, c, d) = make(per);
        let mut items: Vec<Item> = Vec::with_capacity(per * 4);
        items.extend(a.iter().map(|v| Item::A(*v)));
        items.extend(b.iter().map(|v| Item::B(*v)));
        items.extend(c.iter().map(|v| Item::C(*v)));
        items.extend(d.iter().map(|v| Item::D(*v)));
        Prepared {
            a,
            b,
            c,
            d,
            items,
            count: per * 4,
        }
    }

    /// Thin payload: `count` single-field items. Same code path as the mixed one,
    /// less work per item, so the cost of reaching each item's encoder shows up.
    pub fn prepare_thin(count: usize) -> Prepared {
        let mut a = Vec::with_capacity(count);
        for i in 0..count {
            a.push(N1 {
                x: splitmix(i as u64),
            });
        }
        let items: Vec<Item> = a.iter().map(|v| Item::A(*v)).collect();
        Prepared {
            a,
            b: Vec::new(),
            c: Vec::new(),
            d: Vec::new(),
            items,
            count,
        }
    }

    impl Prepared {
        /// The heterogeneous list a `dyn` design has to build: one fat pointer per
        /// item, in the same order the mono and dict variants visit.
        pub fn mixed(&self) -> Vec<&dyn Encode> {
            let mut mixed: Vec<&dyn Encode> = Vec::with_capacity(self.count);
            mixed.extend(self.a.iter().map(|v| v as &dyn Encode));
            mixed.extend(self.b.iter().map(|v| v as &dyn Encode));
            mixed.extend(self.c.iter().map(|v| v as &dyn Encode));
            mixed.extend(self.d.iter().map(|v| v as &dyn Encode));
            mixed
        }
    }

    /// Checksum over the encoded output, so every variant is proven to produce the
    /// same bytes.
    #[inline(always)]
    pub fn digest(out: &str) -> u64 {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for &b in out.as_bytes() {
            h ^= b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        (h << 8) ^ out.len() as u64
    }

    macro_rules! encode_all {
        ($items:expr, $enc:expr, $out:expr) => {{
            let enc = $enc;
            let out: &mut String = $out;
            for it in $items.iter() {
                enc(it, out);
            }
        }};
    }

    /// (a) monomorphised: one encode loop per concrete type, call inlined.
    #[inline(never)]
    pub fn enc_mono<T: Encode>(xs: &[T], out: &mut String) {
        encode_all!(xs, |v: &T, o: &mut String| v.encode(o), out)
    }

    /// (b) `&dyn Encode` behind a vtable, mixed concrete types in one list.
    #[inline(never)]
    pub fn enc_dyn(xs: &[&dyn Encode], out: &mut String) {
        encode_all!(xs, |v: &&dyn Encode, o: &mut String| v.encode(o), out)
    }

    /// (c) manual dictionary: tagged records, descriptor picked from the tag.
    #[inline(never)]
    pub fn enc_dict(xs: &[Item], out: &mut String) {
        encode_all!(
            xs,
            |v: &Item, o: &mut String| {
                let tag = match v {
                    Item::A(_) => 0,
                    Item::B(_) => 1,
                    Item::C(_) => 2,
                    Item::D(_) => 3,
                };
                (ENCODE_OPS[tag].encode)(v, o)
            },
            out
        )
    }

    /// One timed call: clear, encode the whole input, report the byte count. The
    /// digest is computed outside the timer, so the checksum costs nothing and the
    /// measurement is the encode path alone.
    #[inline(never)]
    pub fn encode(variant: Variant, p: &Prepared, mixed: &[&dyn Encode], out: &mut String) -> u64 {
        out.clear();
        match variant {
            Variant::Mono => {
                enc_mono(&p.a, out);
                enc_mono(&p.b, out);
                enc_mono(&p.c, out);
                enc_mono(&p.d, out);
            }
            Variant::Dyn => enc_dyn(mixed, out),
            Variant::Dict => enc_dict(&p.items, out),
        }
        out.len() as u64
    }
}

pub use codec::Variant as CodecVariant;
pub use collect::Variant as CollectVariant;
