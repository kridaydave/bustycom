//! Per-item code generation, and the backend boundary.
//!
//! The measured shape: **one module, one `LLVMContext`, one object per item, and
//! both disposed before the next item is read.** `experiments/codegen-feed` prices
//! the arms on the same bundles — feed 0.2092 MiB per 1,000 items with a reused
//! context, 0.0330 with a fresh one, batch 6.021 (28.8x and 182x), and
//! `experiments/pipeline` joins it to the front half in one process: 145.297 MiB at
//! 1,000,000 lines with a fresh context per item against 171.391 with one reused,
//! while the batch arm is 242.133. One module is 24.6 MiB over an empty context
//! (52.6 against 28.0 at 100k), which is why a whole-CGU module is not an option.
//!
//! What the real backend must do differently from the prototype is the work this
//! crate exists for: the prototype built its IR from bundle rows, and this one
//! builds it from `MirBody` — real types, real terminators, real calls. Nothing
//! about the feeding shape changes; the IR's provenance does.

use busty_diag::{Code, Diags};
use busty_mir::MirBody;
use busty_mono::Instance;
use busty_span::Span;
use busty_store::DefId;

/// One item's worth of work: the body, and the instantiations it needs.
pub struct CodegenItem<'a> {
    pub def: DefId,
    pub symbol: &'a str,
    pub mir: &'a MirBody,
    pub instances: &'a [Instance],
}

/// One emitted object file's bytes.
pub struct Object {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// The seam the LLVM backend sits behind. A build without the `llvm` feature still
/// compiles the whole compiler: the driver runs the same phases and this trait
/// refuses, with a code, at the point codegen would have run.
pub trait Backend {
    /// Build, verify, optimise and emit one item, then dispose its module and
    /// context. The contract is that nothing of this item is resident after the
    /// call returns — that is what the feed's measured slope is a statement about.
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, ()>;

    /// Strings the linker needs from this backend (LLVM's runtime flavour).
    fn name(&self) -> &'static str;
}

/// The default backend when no LLVM is configured: it refuses by name.
pub struct RefuseBackend;

impl Backend for RefuseBackend {
    fn codegen_item(&mut self, item: CodegenItem<'_>) -> Result<Object, ()> {
        let _ = item;
        Err(())
    }

    fn name(&self) -> &'static str {
        "refuse"
    }
}

/// Codegen one item, reporting a refusal as a diagnostic.
pub fn codegen_item(
    backend: &mut dyn Backend,
    item: CodegenItem<'_>,
    span: Span,
    diags: &mut Diags,
) -> Option<Object> {
    let def = item.def;
    match backend.codegen_item(item) {
        Ok(object) => Some(object),
        Err(()) => {
            diags.error(
                Code::NOT_BUILT,
                span,
                format!("code generation for def {def} is not implemented in this build (backend: {})",
                        backend.name()),
            );
            None
        }
    }
}

/// One `LLVMContext` per item is what the fresh-context arm measures, and the
/// type is here so the shape is visible in the tree rather than only in prose.
#[derive(Default)]
pub struct ContextPool {
    live: std::cell::Cell<u32>,
}

impl ContextPool {
    /// The invariant the budget is written on: at most one context at a time.
    /// Acquiring a second while one is live is refused — that is the batch arm's
    /// shape, and the fresh-context arm is 26.09 MiB cheaper at 1M lines.
    pub fn acquire(&self) -> Option<ContextGuard<'_>> {
        if self.live.get() != 0 {
            return None;
        }
        self.live.set(1);
        Some(ContextGuard { pool: self })
    }

    pub fn live_contexts(&self) -> u32 {
        self.live.get()
    }
}

pub struct ContextGuard<'a> {
    pool: &'a ContextPool,
}

impl Drop for ContextGuard<'_> {
    fn drop(&mut self) {
        self.pool.live.set(0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_context_is_refused_while_one_is_live() {
        let pool = ContextPool::default();
        {
            let _guard = pool.acquire().expect("first context");
            assert!(pool.acquire().is_none(), "two live contexts is the batch shape, not the feed's");
        }
        assert!(pool.acquire().is_some(), "the context is taken again after disposal");
    }
}
