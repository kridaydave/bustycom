//! The `VecDeque` ring's calls.
//!
//! The ring itself is in `std_runtime.c`: a block of `cap` slots, a head index
//! and the live length, with every position `i` in front-to-back order read as
//! slot `(head + i) % cap`. What this module decides is what the runtime cannot:
//! how wide an element is here, which entry point an operation is, and the shape
//! of the answer — an `Option<T>` for a pop, the block for a constructor, an
//! element's address for an iteration step.
//!
//! Order is the whole contract, so the lowering answers in logical order and
//! never in slot order: a wrapped ring is walked front to back by asking for
//! `0, 1, … len - 1`, which is the same walk a linear one gets.

use busty_mir::{Local, Operand};
use crate::irwrite;
use busty_store::{BuiltinKind, Intrinsic, Ty};

use crate::{align_of, size_of, value_of, CodegenItem, TempCounter};

/// The runtime functions a module that names a `VecDeque` declares.
pub const DECLARATIONS: [&'static str; 10] = [
    "declare ptr @busty_deque_new(i64 noundef, i64 noundef)",
    "declare void @busty_deque_push_back(ptr noundef, ptr noundef)",
    "declare void @busty_deque_push_front(ptr noundef, ptr noundef)",
    "declare i32 @busty_deque_pop_back(ptr noundef, ptr noundef)",
    "declare i32 @busty_deque_pop_front(ptr noundef, ptr noundef)",
    "declare void @busty_deque_clear(ptr noundef)",
    "declare void @busty_deque_reserve(ptr noundef, i64 noundef)",
    "declare i64 @busty_deque_len(ptr noundef)",
    "declare ptr @busty_deque_at(ptr noundef, i64 noundef)",
    "declare void @busty_deque_free(ptr noundef)",
];

pub fn is_deque(intrinsic: Intrinsic) -> bool {
    intrinsic.is_deque()
}

pub fn is_deque_adt(item: &CodegenItem<'_>, def: busty_store::DefId) -> bool {
    item.builtin_kind(def) == Some(BuiltinKind::VecDeque)
}

/// The element's type behind a `VecDeque<T>`.
fn elem_of(item: &CodegenItem<'_>, ty: Ty) -> Result<Ty, String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a deque operation over `{}`, which is not a deque", ty.name()));
    };
    let row = item.builtin_row(def).filter(|row| row.kind == BuiltinKind::VecDeque);
    let Some(row) = row else {
        return Err("a deque operation over a type that is not the prelude's `VecDeque`".to_owned());
    };
    row.args
        .first()
        .copied()
        .ok_or_else(|| "a `VecDeque` instantiation with no element".to_owned())
}

/// The ring's block pointer out of its one-word struct value.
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

/// Emit one `VecDeque` operation. `dest_ty` is the answer's type: the deque for
/// `new`, an `Option<T>` for a pop, a `usize` for `len`, and the element's
/// borrow for an iteration step.
pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    args: &[Operand],
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    // The deque type is the answer's for a constructor and the first argument's
    // for everything else.
    let deque_ty = match intrinsic {
        Intrinsic::DequeNew => dest_ty,
        _ => {
            let (_, ty) = value_of(item, &args[0], temps, ir)?;
            ty
        }
    };
    let elem = elem_of(item, deque_ty)?;
    let store_result = |ir: &mut String, ty: &str, value: &str| {
        ir.push_str(&format!("  store {ty} {value}, ptr %l{}\n", dest.0));
    };
    match intrinsic {
        Intrinsic::DequeNew => {
            let esize = size_of(item, elem) as u64;
            let (capacity, _) = value_of(item, &args[0], temps, ir)?;
            let block = temps.next();
            ir.push_str(&format!(
                "  %{block} = call ptr @busty_deque_new(i64 {esize}, i64 {capacity})\n"
            ));
            let adt_ty = item.llvm(dest_ty);
            let value = temps.next();
            ir.push_str(&format!("  %{value} = insertvalue {adt_ty} undef, ptr %{block}, 0\n"));
            store_result(ir, &adt_ty, &format!("%{value}"));
        }
        Intrinsic::DequePushBack | Intrinsic::DequePushFront => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            let element = address_of(item, &args[1], temps, ir)?;
            let symbol = if matches!(intrinsic, Intrinsic::DequePushBack) {
                "busty_deque_push_back"
            } else {
                "busty_deque_push_front"
            };
            ir.push_str(&format!("  call void @{symbol}(ptr noundef %{block}, ptr noundef {element})\n"));
        }
        Intrinsic::DequePopBack | Intrinsic::DequePopFront => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            let symbol = if matches!(intrinsic, Intrinsic::DequePopBack) {
                "busty_deque_pop_back"
            } else {
                "busty_deque_pop_front"
            };
            let elem_ty = item.llvm(elem);
            let out = temps.slot(&elem_ty);
            let answer = temps.next();
            ir.push_str(&format!(
                "  %{answer} = call i32 @{symbol}(ptr noundef %{block}, ptr noundef %{out})\n"
            ));
            // The answer is `Option<T>`: rustc's pop is `None` only when the
            // deque was empty, and the runtime says which it was.
            let option_ty = item.llvm(dest_ty);
            let present = temps.next();
            ir.push_str(&format!("  %{present} = icmp ne i32 %{answer}, 0\n"));
            // An option whose payload leaves a bit pattern unused *is* that payload:
            // `None` is the pattern, and the empty answer is the only place it is
            // written. The slot starts zeroed so no path reads a value the runtime
            // did not write.
            if let Some(niche) = busty_store::option_niche(dest_ty, item.layouts) {
                if elem_ty != "void" {
                    ir.push_str(&format!("  store {elem_ty} zeroinitializer, ptr %{out}\n"));
                }
                let value = temps.next();
                ir.push_str(&format!("  %{value} = load {elem_ty}, ptr %{out}\n"));
                let none = crate::niche_none_text(item, option_ty.as_str(), niche);
                let chosen = temps.next();
                ir.push_str(&format!(
                    "  %{chosen} = select i1 %{present}, {elem_ty} %{value}, {elem_ty} {none}\n"
                ));
                store_result(ir, &option_ty, &irwrite::ssa(&chosen));
                return Ok(());
            }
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
        Intrinsic::DequeClear => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            ir.push_str(&format!("  call void @busty_deque_clear(ptr noundef %{block})\n"));
        }
        Intrinsic::DequeReserve => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            let (additional, _) = value_of(item, &args[1], temps, ir)?;
            ir.push_str(&format!("  call void @busty_deque_reserve(ptr noundef %{block}, i64 {additional})\n"));
        }
        Intrinsic::DequeLen => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            let len = temps.next();
            ir.push_str(&format!("  %{len} = call i64 @busty_deque_len(ptr noundef %{block})\n"));
            store_result(ir, "i64", &format!("%{len}"));
        }
        Intrinsic::DequeAt => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let at = temps.next();
            ir.push_str(&format!("  %{at} = call ptr @busty_deque_at(ptr noundef %{block}, i64 {index})\n"));
            // The loop binds a reference: the address the runtime answers is the
            // borrow itself for a scalar element, and a loaded value for a text
            // one — the loop's binding type says which.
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
        // A by-value walk loads the element where the ring holds it. Nothing in an
        // element owns a buffer — the checker admits only bytes — so the copy is
        // the whole of what the binding takes and the ring's own free overtakes
        // nothing.
        Intrinsic::DequeTake => {
            let (deque_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, deque_ty, &deque_value, temps, ir)?;
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let at = temps.next();
            ir.push_str(&format!("  %{at} = call ptr @busty_deque_at(ptr noundef %{block}, i64 {index})\n"));
            let loaded = temps.next();
            ir.push_str(&format!("  %{loaded} = load {}, ptr %{at}\n", item.llvm(dest_ty)));
            store_result(ir, &item.llvm(dest_ty), &format!("%{loaded}"));
        }
        _ => return Err(format!("{intrinsic:?}, which is not a `VecDeque` operation")),
    }
    Ok(())
}
