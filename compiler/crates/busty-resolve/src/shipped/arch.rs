//! What a `core::arch` name this build does not carry is told.
//!
//! A name under `core::arch` that is not lowered is refused by name with the
//! construct it would have to be, and [`NOT_BUILT_REASONS`] carries the same
//! answer for a name any shipped module declares and this build does not build.

use crate::{GlobSource, ModuleId, Resolution};

/// The names the shipped surface does not build whose *cause* this build can state,
/// as `(path, why)`.
///
/// A refusal is only useful if it says what would have to land for the name to
/// exist: "`core::borrow` ships as a module and `Borrow` is not built in it yet"
/// names the module, and the clause this table appends names the construct. The
/// entry is a wall measured by compiling it, not a guess.
///
/// This is not an inventory of everything the compiler does not build: nothing here
/// decides *whether* a name is refused, the floor's own test does, so a name this
/// build does build never reaches these sites and a row whose name lands stops
/// being reachable at all. Each row is pinned the other way round by a conformance
/// case whose `phrase` is that clause, so a name that is modelled later fails its
/// own case until the row is deleted with it.
///
/// Two rows today: `Any` at both of its spellings, which waits on rustc's
/// receiver rule rather than on floor text.
///
/// This is not an inventory of everything the compiler does not build: nothing here
/// decides *whether* a name is refused, the floor's own test does, so a name this
/// build does build never reaches these sites and a row whose name lands stops
/// being reachable at all. Each row is pinned the other way round by a conformance
/// case whose `phrase` is that clause, so a name that is modelled later fails its
/// own case until the row is deleted with it.
const NOT_BUILT_REASONS: &[(&str, &str)] = &[
    (
        "std::any::Any",
        "the trait rustc impls for every `'static` type by one blanket row, and this build's method \
         lookup answers `(&x).type_id()` with the reference's own row where rustc answers the \
         payload's, so the trait has to wait on rustc's receiver rule (a `&T` receiver naming \
         `Self = T` before `Self = &T`) and on `dyn Any`'s inherent `downcast_ref` — a blanket row \
         without the first is a wrong `TypeId`, which is a worse answer than a missing name",
    ),
    (
        "core::any::Any",
        "the trait rustc impls for every `'static` type by one blanket row, and this build's method \
         lookup answers `(&x).type_id()` with the reference's own row where rustc answers the \
         payload's, so the trait has to wait on rustc's receiver rule (a `&T` receiver naming \
         `Self = T` before `Self = &T`) and on `dyn Any`'s inherent `downcast_ref` — a blanket row \
         without the first is a wrong `TypeId`, which is a worse answer than a missing name",
    ),
];

/// The clause that says why a name in [`NOT_BUILT_REASONS`] is not built, or
/// nothing at all for every other name.
pub(crate) fn not_built_reason(path: &str) -> String {
    match NOT_BUILT_REASONS.iter().find(|(name, _)| *name == path) {
        Some((_, why)) => format!(" — {why}"),
        None => String::new(),
    }
}

/// The last segment of a `core::arch::…`/`std::arch::…` import: the vector
/// intrinsic (or vector type) a crate asked for by name.
pub(crate) fn arch_intrinsic(written: &[String]) -> Option<&str> {
    if written.len() < 3 {
        return None;
    }
    if written[0] != "core" && written[0] != "std" {
        return None;
    }
    if written[1] != "arch" {
        return None;
    }
    written.last().map(String::as_str)
}

/// Whether `segments` names a `core::arch` item this build does not carry: an
/// explicit `core::arch::<arch>::…` path, or a bare name a glob over that module
/// was supposed to bring in. The last segment has to look like one of the
/// module's (`_mm_…`, `__m…`) before a glob is consulted, so a crate that simply
/// forgot to import its own `_helper` is not told about a vector op it never
/// wrote.
pub fn arch_missing(res: &Resolution, from: ModuleId, segments: &[String]) -> bool {
    let Some(last) = segments.last() else {
        return false;
    };
    if segments.len() >= 3 && (segments[0] == "core" || segments[0] == "std") && segments[1] == "arch" {
        return true;
    }
    if !(last.starts_with("_mm_") || last.starts_with("__m")) {
        return false;
    }
    let mut cursor = Some(from);
    while let Some(module) = cursor {
        let scope = res.module(module);
        let arch = scope.globs.iter().any(|glob| match glob.source {
            GlobSource::Module(source) => res.module_name(source) == "core::arch::x86_64",
            GlobSource::Enum(_) => false,
        });
        if arch {
            return true;
        }
        cursor = scope.parent;
    }
    false
}

/// Why `core::arch`'s `name` is absent. A float op is absent on principle — its
/// result at a rounding boundary is the instruction's decision — and an integer
/// op outside the lowered set is absent because the set is closed over what an
/// sse2 kernel calls.
pub fn arch_intrinsic_message(name: &str) -> String {
    if name == "asm" || name == "global_asm" {
        return format!(
            "`{name}!` is not implemented in this build: an `asm!` block is machine code that this backend does not emit, so the name is refused rather than treated as a no-op"
        );
    }
    if name.starts_with("__m") {
        return format!(
            "the vector type `{name}` is not one this build declares: it carries `__m128i`, `__m256i`, `__m128` and `__m128d`, at rustc's widths and alignments"
        );
    }
    let float = name.ends_with("_ps")
        || name.ends_with("_pd")
        || name.ends_with("_ss")
        || name.ends_with("_sd");
    if float {
        format!(
            "the vector op `{name}` is not lowered in this build: a float op's result at a rounding boundary is the instruction's decision and this backend decides nothing there, so the name is refused rather than emulated"
        )
    } else {
        format!(
            "the vector op `{name}` is not lowered in this build: the subset is `__m128i`'s sse2 loads, lane arithmetic, shifts, `cmpgt_epi8`, `movemask_epi8`, `shuffle_epi32`, `set1_epi8`, `cmpeq_epi8` and `and_si128`, with `__m256i`'s `set1_epi8`, `cmpeq_epi8`, `and_si256`, `or_si256`, `loadu_si256`, `load_si256` and `movemask_epi8`, and every name outside it — sse4.1 and later included — is refused by name"
        )
    }
}
