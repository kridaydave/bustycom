//! The `BinaryHeap` block's calls.
//!
//! The heap itself is in `std_runtime.c`: a block of `cap` slots, the live
//! length, the element's width and the element's order kind, with every position
//! `i` a slot at `data + i * esize`. `push` sifts up and `pop` sifts down, and both
//! ask `busty_btree`'s comparator for the order rather than restating it: the
//! element's kind is the `BTreeMap` key's, so one comparator answers two
//! containers.
//!
//! What this module decides is what the runtime cannot: how wide an element is
//! here, which kind its order is, and the shape of the answer — the block for a
//! constructor, an `Option<T>` for a `pop`, a `usize` for a `len`.

use busty_mir::Operand;
use busty_store::{BuiltinKind, Intrinsic, Ty};

use crate::{align_of, size_of, value_of, CodegenItem, TempCounter};

/// The runtime functions a module that names a `BinaryHeap` declares.
pub const DECLARATIONS: [&'static str; 10] = [
    "declare ptr @busty_heap_new(i64 noundef, i64 noundef)",
    "declare ptr @busty_heap_with_capacity(i64 noundef, i64 noundef, i64 noundef)",
    "declare void @busty_heap_reserve(ptr noundef, i64 noundef)",
    "declare void @busty_heap_push(ptr noundef, ptr noundef)",
    "declare i32 @busty_heap_pop(ptr noundef, ptr noundef)",
    "declare void @busty_heap_clear(ptr noundef)",
    "declare i64 @busty_heap_len(ptr noundef)",
    "declare i32 @busty_heap_is_empty(ptr noundef)",
    "declare ptr @busty_heap_at(ptr noundef, i64 noundef)",
    "declare void @busty_heap_free(ptr noundef)",
];

pub fn is_heap(intrinsic: Intrinsic) -> bool {
    intrinsic.is_heap()
}

pub fn is_heap_adt(item: &CodegenItem<'_>, def: busty_store::DefId) -> bool {
    item.builtin_kind(def) == Some(BuiltinKind::BinaryHeap)
}

/// The element's type behind a `BinaryHeap<T>`.
fn elem_of(item: &CodegenItem<'_>, ty: Ty) -> Result<Ty, String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a heap operation over `{}`, which is not a heap", ty.name()));
    };
    let row = item.builtin_row(def).filter(|row| row.kind == BuiltinKind::BinaryHeap);
    let Some(row) = row else {
        return Err("a heap operation over a type that is not the prelude's `BinaryHeap`".to_owned());
    };
    row.args
        .first()
        .copied()
        .ok_or_else(|| "a `BinaryHeap` instantiation with no element".to_owned())
}

/// The block pointer out of its one-word struct value.
fn block_of(
    item: &CodegenItem<'_>,
    ty: Ty,
    value: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let adt_ty = item.llvm(ty);
    let block = temps.next();
    ir.push_str(&format!("  %{block} = extractvalue {adt_ty} {value}, 0\n"));
    Ok(block)
}

/// One operand as a value, plus the address it is read at: the runtime takes an
/// element by address, so a value is stored into a slot of its own.
fn address_of(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (value, ty) = value_of(item, operand, temps, ir)?;
    let slot = temps.slot(&item.llvm(ty));
    ir.push_str(&format!("  store {} {value}, ptr %{slot}, align {}\n", item.llvm(ty), align_of(item, ty)));
    Ok(format!("%{slot}"))
}

/// Emit one `BinaryHeap` operation. `dest_ty` is the answer's type: the heap for a
/// constructor, an `Option<T>` for a `pop`, a `usize` for a `len`.
pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    args: &[Operand],
    dest: busty_mir::Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    // The heap type is the answer's for a constructor and the first argument's for
    // everything else.
    let heap_ty = match intrinsic {
        Intrinsic::HeapNew | Intrinsic::HeapWithCapacity => dest_ty,
        _ => {
            let (_, ty) = value_of(item, &args[0], temps, ir)?;
            ty
        }
    };
    let elem = elem_of(item, heap_ty)?;
    let store_result = |ir: &mut String, ty: &str, value: &str| {
        ir.push_str(&format!("  store {ty} {value}, ptr %l{}\n", dest.0));
    };
    match intrinsic {
        Intrinsic::HeapNew | Intrinsic::HeapWithCapacity => {
            let esize = size_of(item, elem) as u64;
            let (_, kind) = crate::btree::key_shape(elem)?;
            let block = temps.next();
            if matches!(intrinsic, Intrinsic::HeapNew) {
                ir.push_str(&format!(
                    "  %{block} = call ptr @busty_heap_new(i64 {esize}, i64 {kind})\n"
                ));
            } else {
                let (capacity, _) = value_of(item, &args[0], temps, ir)?;
                // The one capacity check, the vector's own: past `isize::MAX` bytes
                // rustc panics `capacity overflow` rather than multiplying to a
                // short block. The runtime multiplies `n * esize` itself, and it
                // cannot reach a module's panic helper — so the bound is checked
                // here, before the call.
                let _ = crate::allocation_bytes(&capacity, esize, temps, ir);
                ir.push_str(&format!(
                    "  %{block} = call ptr @busty_heap_with_capacity(i64 {esize}, i64 {kind}, i64 {capacity})\n"
                ));
            }
            let adt_ty = item.llvm(dest_ty);
            let value = temps.next();
            ir.push_str(&format!("  %{value} = insertvalue {adt_ty} undef, ptr %{block}, 0\n"));
            store_result(ir, &adt_ty, &format!("%{value}"));
        }
        Intrinsic::HeapPush => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            let element = address_of(item, &args[1], temps, ir)?;
            ir.push_str(&format!("  call void @busty_heap_push(ptr noundef %{block}, ptr noundef {element})\n"));
        }
        Intrinsic::HeapPop => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            let elem_ty = item.llvm(elem);
            let out = temps.slot(&elem_ty);
            let answer = temps.next();
            ir.push_str(&format!("  %{answer} = call i32 @busty_heap_pop(ptr noundef %{block}, ptr noundef %{out})\n"));
            // The answer is `Option<T>`: rustc's `pop` is `None` only when the heap
            // was empty, and the runtime says which it was.
            let option_ty = item.llvm(dest_ty);
            let present = temps.next();
            ir.push_str(&format!("  %{present} = icmp ne i32 %{answer}, 0\n"));
            let (some_bb, none_bb, join_bb) = (temps.next(), temps.next(), temps.next());
            ir.push_str(&format!("  br i1 %{present}, label %{some_bb}, label %{none_bb}\n"));
            ir.push_str(&format!("{none_bb}:\n"));
            ir.push_str(&format!("  store {option_ty} zeroinitializer, ptr %l{}\n", dest.0));
            ir.push_str(&format!("  br label %{join_bb}\n"));
            ir.push_str(&format!("{some_bb}:\n"));
            let tagged = temps.next();
            ir.push_str(&format!("  %{tagged} = insertvalue {option_ty} undef, i1 true, 0\n"));
            if elem_ty == "void" {
                store_result(ir, &option_ty, &format!("%{tagged}"));
            } else {
                let value = temps.next();
                ir.push_str(&format!("  %{value} = load {elem_ty}, ptr %{out}\n"));
                let full = temps.next();
                ir.push_str(&format!("  %{full} = insertvalue {option_ty} %{tagged}, {elem_ty} %{value}, 1\n"));
                store_result(ir, &option_ty, &format!("%{full}"));
            }
            ir.push_str(&format!("  br label %{join_bb}\n"));
            ir.push_str(&format!("{join_bb}:\n"));
        }
        Intrinsic::HeapClear => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            ir.push_str(&format!("  call void @busty_heap_clear(ptr noundef %{block})\n"));
        }
        Intrinsic::HeapReserve => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            let (additional, _) = value_of(item, &args[1], temps, ir)?;
            let _ = crate::allocation_bytes(&additional, size_of(item, elem) as u64, temps, ir);
            ir.push_str(&format!("  call void @busty_heap_reserve(ptr noundef %{block}, i64 {additional})\n"));
        }
        Intrinsic::HeapLen => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            let len = temps.next();
            ir.push_str(&format!("  %{len} = call i64 @busty_heap_len(ptr noundef %{block})\n"));
            store_result(ir, "i64", &format!("%{len}"));
        }
        Intrinsic::HeapIsEmpty => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            let empty = temps.next();
            ir.push_str(&format!("  %{empty} = call i32 @busty_heap_is_empty(ptr noundef %{block})\n"));
            let as_bool = temps.next();
            ir.push_str(&format!("  %{as_bool} = icmp ne i32 %{empty}, 0\n"));
            store_result(ir, "i1", &format!("%{as_bool}"));
        }
        Intrinsic::HeapAt => {
            let (heap_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, heap_ty, &heap_value, temps, ir)?;
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let at = temps.next();
            ir.push_str(&format!("  %{at} = call ptr @busty_heap_at(ptr noundef %{block}, i64 {index})\n"));
            // Storage order, read at the block's own width: the runtime multiplies
            // the index by the element's size, which is why the element type
            // travels on the call and not the index's width.
            match dest_ty {
                Ty::Str => {
                    let loaded = temps.next();
                    ir.push_str(&format!("  %{loaded} = load {{ ptr, i64 }}, ptr %{at}\n"));
                    store_result(ir, "{ ptr, i64 }", &format!("%{loaded}"));
                }
                _ => {
                    store_result(ir, "ptr", &format!("%{at}"));
                }
            }
        }
        _ => return Err(format!("{intrinsic:?}, which is not a `BinaryHeap` operation")),
    }
    Ok(())
}
