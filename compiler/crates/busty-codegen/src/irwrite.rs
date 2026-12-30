//! Appending IR text without a temporary `String` and without the formatter.
//!
//! `module_text_into` used to build every line with `format!` and copy the
//! result into the module buffer: one allocation and one pass through
//! `core::fmt` per instruction line, plus one allocation per type text
//! (`CodegenItem::llvm`). callgrind prices that write at 22.3% of the item pass
//! on `tier:10k`, with `format_inner` and the allocator the largest parts of it
//! (BUST-325). The appenders here write the same bytes straight into the
//! buffer, so a line costs a handful of `push_str` copies and a decimal.
//!
//! Every function here must reproduce the text `LlvmBackend::llvm` and
//! `format!` produced, byte for byte: the IR text is what the object was
//! assembled from, so a difference here is a difference in the artifact.

use busty_store::{ElemTy, Ty};

use super::{elem_ty, CodegenItem};

/// `v` in decimal, appended. The writer's numbers are register indices,
/// instruction offsets and integer literals, all of which fit a `u64`.
pub(crate) fn dec(out: &mut String, v: u64) {
    let mut buf = [0u8; 20];
    let mut at = buf.len();
    let mut n = v;
    loop {
        at -= 1;
        buf[at] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    out.push_str(std::str::from_utf8(&buf[at..]).unwrap_or("0"));
}

/// The LLVM type text of `ty`, appended: `LlvmBackend::llvm` with no `String`
/// per call and no allocation at all below an array or a tuple element.
pub(crate) fn ty(out: &mut String, item: &CodegenItem<'_>, ty: Ty) {
    match ty {
        Ty::Bool => out.push_str("i1"),
        Ty::Char => out.push_str("i32"),
        Ty::Int(int) => {
            out.push('i');
            dec(out, int.bits() as u64);
        }
        Ty::Float(busty_store::FloatTy::F32) => out.push_str("float"),
        Ty::Float(busty_store::FloatTy::F64) => out.push_str("double"),
        Ty::Unit | Ty::Never => out.push_str("void"),
        // A reference to a type with no size is rustc's two-word pointer: the
        // data word beside the pointee's length, exactly the pair
        // [`busty_store::size_of`] measures at 16. Every other reference is one
        // word — which is what a `&T` of a sized `T` has always been.
        Ty::Ref { .. } => out.push_str(fat_ref(item, ty).then_some("{ ptr, i64 }").unwrap_or("ptr")),
        // An applied generic's reference is still one pointer: the template's
        // layout may be an `App` row rather than its specialised `Adt`, but the
        // reference is the address of that value, never a 32-bit placeholder.
        Ty::AppRef { .. } => out.push_str("ptr"),
        Ty::Array { elem, len } => {
            out.push('[');
            dec(out, len);
            out.push_str(" x ");
            // The element is a *value* position: `[3 x void]` is not a type, so a
            // zero-sized element is `[3 x {}]`. This is the array's own spelling, not
            // a load or a store, which is why the element-site fix above did not
            // reach it.
            value_ty(out, item, elem_ty(item, elem));
            out.push(']');
        }
        Ty::Slice { .. } | Ty::Str | Ty::StrMut | Ty::BoxSlice { .. } | Ty::BoxStr | Ty::BoxUnsized(_) => {
            out.push_str("{ ptr, i64 }")
        }
        // `str` and `dyn Trait` are unsized: they are never values, so no LLVM
        // type describes either, and a body that reaches here is a refusal the
        // checker should have made.
        Ty::StrPointee | Ty::DynPointee { .. } | Ty::SlicePointee { .. } => out.push_str("void"),
        Ty::Vec { .. } | Ty::ChainSeq { .. } => out.push_str("{ ptr, i64, i64 }"),
        Ty::String => out.push_str("{ ptr, i64, i64 }"),
        Ty::Option { elem } => {
            // An option whose payload leaves a bit pattern unused *is* that payload:
            // `None` is the pattern, `Some(v)` the value itself.
            if busty_store::elem_niche(elem, item.layouts).is_some() {
                value_ty(out, item, elem_ty(item, elem));
            } else {
                out.push_str("{ i1, ");
                value_ty(out, item, elem_ty(item, elem));
                out.push_str(" }");
            }
        }
        // A smart pointer's own word is the block's address, except where the
        // pointee has no size: `Arc<dyn Trait>` holds that address beside the
        // table the coercion chose, the same two words `size_of`'s own `Ty::Ptr`
        // arm measures at 16.
        Ty::Ptr(row) => out.push_str(fat_pointee(item, row).then_some("{ ptr, ptr }").unwrap_or("ptr")),
        Ty::FnPtr(_) | Ty::FnItem(_) | Ty::Box(_) => out.push_str("ptr"),
        Ty::RefTo { .. } => out.push_str("ptr"),
        // The raw pointer beside it: `*const CStr` is the same pair. A raw
        // pointer to a *trait object* is the other pair — the value's address
        // beside its table — because the second word is a vtable and not a
        // length, and reading one of the two spellings as the other addresses
        // the wrong word.
        // An object *type* as the pointee is the pair. A pointer to an *owning*
        // object points at a sized two-word value and is one word, so the
        // element's own `owned` word decides which spelling this is.
        Ty::RawPtr { elem: ElemTy::Dyn { owned: false, .. }, .. } => out.push_str("{ ptr, ptr }"),
        Ty::RawPtr { .. } => out.push_str(fat_ref(item, ty).then_some("{ ptr, i64 }").unwrap_or("ptr")),
        Ty::PrimRef { .. } => out.push_str("ptr"),
        // `Option<&T>` is the reference itself, and `Option<&mut T>` the same: the
        // null data word is its `None`. A raw pointer's null is a value, so
        // `Option<*const T>` keeps its tag beside the address.
        Ty::OptRef { raw: true, .. } => out.push_str("{ i1, ptr }"),
        Ty::OptRef { elem, mutable, .. } => {
            value_ty(out, item, Ty::optref_payload(elem, mutable, false))
        }
        Ty::Closure(_) => out.push_str("{ ptr, ptr }"),
        Ty::Dyn { .. } => out.push_str("{ ptr, ptr }"),
        Ty::Adt(def) => match item.layout(def) {
            Some(layout) if layout.is_zst() => out.push_str("void"),
            _ => {
                out.push_str("%adt");
                dec(out, def as u64);
            }
        },
        Ty::Tuple(index) => match item.tuples.get(index as usize) {
            Some(elements) => {
                out.push_str("{ ");
                let mut first = true;
                for element in elements {
                    if !first {
                        out.push_str(", ");
                    }
                    first = false;
                    value_ty(out, item, *element);
                }
                out.push_str(" }");
            }
            None => out.push_str("void"),
        },
        Ty::IntVar(_) | Ty::FloatVar(_) => out.push_str("i32"),
        Ty::Param(_)
        | Ty::GenVar(_)
        | Ty::App(_)
        | Ty::AppRef { .. }
        | Ty::ParamRef { .. }
        | Ty::GenRef { .. }
        | Ty::Assoc(_)
        | Ty::AssocRef { .. }
        | Ty::ArrayParam { .. }
        | Ty::Const(_)
        | Ty::ConstParam(_)
        | Ty::Opaque(_) => out.push_str("i32"),
    }
}

/// The type text a value sits in: `ty`, except that a type of no bytes is the
/// empty struct `{}`.
pub(crate) fn value_ty(out: &mut String, item: &CodegenItem<'_>, ty: Ty) {
    if is_void(item, ty) {
        out.push_str("{}");
    } else {
        self::ty(out, item, ty);
    }
}

/// Whether a value of `ty` is a pair of words: the `{ ptr, i64 }` a fat pointer or
/// a slice is, and the only struct an option's payload can be once a niche puts
/// its `None` in the payload's own first word.
pub(crate) fn ty_is_pair(item: &CodegenItem<'_>, ty: Ty) -> bool {
    let mut out = String::with_capacity(16);
    self::ty(&mut out, item, ty);
    out.starts_with('{')
}

/// Whether a reference-like type is the two-word pair: a reference, or a raw
/// pointer, to a value with no size. rustc's `&CStr` is `{ ptr, i64 }` — the
/// data word beside the length — where every reference to a sized value is one
/// `ptr`. `Ty::OptRef` is not asked: its `{ i1, ptr }` spelling is the same
/// 16 bytes `Option<&CStr>` measures, and nothing builds one from a fat pair.
pub(crate) fn fat_ref(item: &CodegenItem<'_>, ty: Ty) -> bool {
    match ty {
        Ty::Ref { def, .. } => busty_store::no_size(Ty::Adt(def), item.layouts),
        Ty::RawPtr { elem, .. } => elem.inline().is_some_and(|pointee| busty_store::no_size(pointee, item.layouts)),
        _ => false,
    }
}

/// Whether a smart pointer's pointee is one of the two with no size — an object
/// or a `str` — which is the pair of words [`busty_store::size_of`] gives it.
pub(crate) fn fat_pointee(item: &CodegenItem<'_>, row: u32) -> bool {
    matches!(item.pointees.get(row as usize).copied(), Some(Ty::DynPointee { .. } | Ty::StrPointee))
}

/// Whether `ty` has no LLVM type at all — `llvm()` answers `void` for it.
pub(crate) fn is_void(item: &CodegenItem<'_>, ty: Ty) -> bool {
    match ty {
        Ty::Unit | Ty::Never | Ty::StrPointee | Ty::DynPointee { .. } => true,
        Ty::Adt(def) => matches!(item.layout(def), Some(layout) if layout.is_zst()),
        Ty::Tuple(index) => item.tuples.get(index as usize).is_none(),
        _ => false,
    }
}

/// One spill: `  store <ty> <value>, ptr %l<dest>`, unless the type has no
/// bytes — a store of one is not an instruction.
pub(crate) fn spill(out: &mut String, item: &CodegenItem<'_>, ty: Ty, value: &str, dest: u32) {
    if is_void(item, ty) {
        return;
    }
    out.push_str("  store ");
    self::ty(out, item, ty);
    out.push(' ');
    out.push_str(value);
    out.push_str(", ptr %l");
    dec(out, dest as u64);
    out.push('\n');
}

/// One spill of a named temporary: `spill` with the `%` the name is used under.
pub(crate) fn spill_temp(out: &mut String, item: &CodegenItem<'_>, ty: Ty, temp: &str, dest: u32) {
    if is_void(item, ty) {
        return;
    }
    out.push_str("  store ");
    self::ty(out, item, ty);
    out.push_str(" %");
    out.push_str(temp);
    out.push_str(", ptr %l");
    dec(out, dest as u64);
    out.push('\n');
}

/// A list of already-rendered parts, `", "`-separated, appended without the
/// `String` a `join` allocates.
pub(crate) fn joined(out: &mut String, parts: &[String]) {
    let mut first = true;
    for part in parts {
        if !first {
            out.push_str(", ");
        }
        first = false;
        out.push_str(part);
    }
}

/// `  %<temp> = load ptr, ptr <pointer>`: an address read out of the place that
/// holds it, which is the line every dereference emits.
pub(crate) fn load_ptr(out: &mut String, temp: &str, pointer: &str) {
    out.push_str("  %");
    out.push_str(temp);
    out.push_str(" = load ptr, ptr ");
    out.push_str(pointer);
    out.push('\n');
}

/// The head of `  %<temp> = getelementptr inbounds <ty>, ptr <pointer>`: the
/// indices and the newline are the caller's, because the shape of an address
/// depends on what is being indexed.
pub(crate) fn gep(out: &mut String, temp: &str, item: &CodegenItem<'_>, ty: Ty, pointer: &str) {
    out.push_str("  %");
    out.push_str(temp);
    out.push_str(" = getelementptr inbounds ");
    self::ty(out, item, ty);
    out.push_str(", ptr ");
    out.push_str(pointer);
}

/// The name a temporary is referred to by: `%` and its stem, built without the
/// `format!` that this name costs once per instruction.
pub(crate) fn ssa(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 1);
    out.push('%');
    out.push_str(name);
    out
}

/// A local's own slot: `%l<n>`, the name `place_address` starts every walk from.
pub(crate) fn local_name(n: u32) -> String {
    let mut out = String::with_capacity(10);
    out.push_str("%l");
    dec(&mut out, n as u64);
    out
}

/// `  %<temp> = load <ty>, ptr <pointer>`: one load of a typed place.
pub(crate) fn load_ty(out: &mut String, temp: &str, ty: &str, pointer: &str) {
    out.push_str("  %");
    out.push_str(temp);
    out.push_str(" = load ");
    out.push_str(ty);
    out.push_str(", ptr ");
    out.push_str(pointer);
    out.push('\n');
}

/// `  %<temp> = <op> <from> <value> to <to>`: one conversion line, the shape
/// every integer, float and pointer cast in `cast_value` writes.
pub(crate) fn cast(out: &mut String, temp: &str, op: &str, from: &str, value: &str, to: &str) {
    out.push_str("  %");
    out.push_str(temp);
    out.push_str(" = ");
    out.push_str(op);
    out.push(' ');
    out.push_str(from);
    out.push(' ');
    out.push_str(value);
    out.push_str(" to ");
    out.push_str(to);
    out.push('\n');
}
