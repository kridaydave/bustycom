//! The `BTreeMap` and `BTreeSet` table's calls.
//!
//! The table itself is in `std_runtime.c`: a sorted array, ordered by the
//! key's bytes for a scalar width (with the sign bit flipped for a signed
//! key, which is what makes the byte order the value order) and by content
//! for a `&str`/`String` key or a `&String` one. What this module decides is
//! what the runtime cannot: how wide a key and a value are here, which entry
//! point an operation is, and the shape of the answer — an `Option<&V>`, an
//! `Option<V>`, a reference, an entry value.
//!
//! A lookup takes the key by the value the checker checked: for a scalar key
//! that is `&K` (the same shape the hash table's `key_address` reads), and
//! for a text key it is a `&str` borrowed from the `String` — the checker
//! hands lookups a `&str` there, and the runtime hashes and compares the
//! content the same way. A `&String` key is looked up by the reference itself,
//! which is the one word the table stores for it: every key address for that
//! shape is a slot holding the pointer, and the comparator steps it.

use busty_mir::{Local, Operand, Place};
use crate::hashmap::store_option_value;
use crate::irwrite;
use busty_store::{BuiltinKind, Intrinsic, Ty};

use crate::{align_of, size_of, value_of, CodegenItem, TempCounter};

/// The runtime functions a module that names a `BTreeMap` or a `BTreeSet`
/// declares.
pub const DECLARATIONS: [&'static str; 22] = [
    "declare ptr @busty_btree_new(i64 noundef, i64 noundef, i64 noundef, i64 noundef)",
    "declare ptr @busty_btree_new_with_cmp(i64 noundef, i64 noundef, i64 noundef, i64 noundef, ptr noundef)",
    "declare i32 @busty_btree_insert(ptr noundef, ptr noundef, ptr noundef, ptr noundef)",
    "declare i32 @busty_btree_insert_absent(ptr noundef, ptr noundef, ptr noundef)",
    "declare void @busty_btree_release_unstored_key(ptr noundef, ptr noundef)",
    "declare ptr @busty_btree_get(ptr noundef, ptr noundef)",
    "declare i32 @busty_btree_contains(ptr noundef, ptr noundef)",
    "declare i32 @busty_btree_remove(ptr noundef, ptr noundef, ptr noundef)",
    "declare i64 @busty_btree_len(ptr noundef)",
    "declare ptr @busty_btree_key_at(ptr noundef, i64 noundef)",
    "declare ptr @busty_btree_val_at(ptr noundef, i64 noundef)",
    "declare void @busty_btree_take_key(ptr noundef, i64 noundef, ptr noundef)",
    "declare void @busty_btree_take_val(ptr noundef, i64 noundef, ptr noundef)",
    "declare void @busty_btree_free(ptr noundef)",
    "declare void @busty_btree_clear(ptr noundef)",
    "declare i64 @busty_btree_bound(ptr noundef, ptr noundef, i64 noundef)",
    "declare void @busty_btree_release_bound(ptr noundef, ptr noundef)",
    "declare void @busty_btree_append(ptr noundef, ptr noundef)",
    "declare void @busty_btree_entry_missing()",
    "declare void @busty_btree_entry_insert(ptr noundef, ptr noundef, ptr noundef, ptr noundef)",
    "declare void @busty_btree_entry_remove(ptr noundef, ptr noundef, ptr noundef)",
    "declare void @busty_btree_entry_remove_entry(ptr noundef, ptr noundef, ptr noundef, ptr noundef)",
];

pub fn is_btree(intrinsic: Intrinsic) -> bool {
    intrinsic.is_btree()
}

pub fn is_btree_adt(item: &CodegenItem<'_>, def: busty_store::DefId) -> bool {
    matches!(item.builtin_kind(def), Some(BuiltinKind::BTreeMap | BuiltinKind::BTreeSet))
}

/// The key's and value's types behind a `BTreeMap<K, V>`, and the element and
/// the empty value slot behind a `BTreeSet<T>` — the two are one table, and a
/// set is the same row at value width 0.
fn map_parts(item: &CodegenItem<'_>, ty: Ty) -> Result<(Ty, Ty), String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a map operation over `{}`, which is not a map", ty.name()));
    };
    let row = item
        .builtin_row(def)
        .filter(|row| matches!(row.kind, BuiltinKind::BTreeMap | BuiltinKind::BTreeSet));
    let Some(row) = row else {
        return Err("a map operation over a type that is not the prelude's `BTreeMap` or `BTreeSet`".to_owned());
    };
    match (row.kind, row.args.first().copied(), row.args.get(1).copied()) {
        (BuiltinKind::BTreeMap, Some(key), Some(value)) => Ok((key, value)),
        (BuiltinKind::BTreeSet, Some(elem), _) => Ok((elem, Ty::Unit)),
        _ => Err("a map instantiation with no key or no value".to_owned()),
    }
}

/// Whether the table owns the buffer each key's words point at.
///
/// The checker admits exactly six key types — an integer, a `bool`, a `char`, a
/// `&str`, a `String` and a `&String` (`btree_key_width`) — and of those only
/// `String` owns a buffer: a `&str` borrows what someone else owns, a `&String`
/// borrows the whole string, and a scalar holds nothing. So this is total over
/// the keys that can reach it, and a `String` nested in a struct cannot, because
/// a struct is refused as a key.
fn key_is_owned(key: Ty) -> bool {
    key == Ty::String
}

/// The runtime's `kind` for a text key stored behind one pointer — a `&String`,
/// whose slot is the address the comparator reads the text through.
const TEXT_REF_KIND: u64 = 0x40;

/// The runtime's `kind` for a key of this crate's own type: the table orders it
/// by calling the comparator the key's `#[derive(Ord)]` wrote, which the block
/// is created with, instead of reading the key's bytes.
const USER_KIND: u64 = 0x100;

/// Whether a `RefTo` row's pointee is the built-in `String`: the one text type
/// whose reference the table reads through.
fn points_to_a_string(item: &CodegenItem<'_>, pointee: u32) -> bool {
    matches!(item.pointees.get(pointee as usize), Some(Ty::String))
}

/// Widths for the runtime: the key's slot width (its layout size; a `&str`
/// key's two words, a `&String` key's one) and its `kind` code — 0 for a text
/// key, `TEXT_REF_KIND` for text behind one pointer, the scalar width
/// otherwise, with the top bit set for a signed key.
fn key_shape(item: &CodegenItem<'_>, key: Ty) -> Result<(u64, u64), String> {
    match key {
        Ty::Str | Ty::String => Ok((16, 0)),
        Ty::RefTo { pointee, mutable: false } if points_to_a_string(item, pointee) => Ok((8, TEXT_REF_KIND)),
        Ty::Bool => Ok((1, 1)),
        Ty::Char => Ok((4, 4)),
        Ty::Int(int) => {
            let width = u64::from(int.bits() / 8);
            let kind = if int.signed() { width | 0x80 } else { width };
            Ok((width, kind))
        }
        // A type of this crate: its slot is its own layout, and the order is the
        // comparator the constructor is handed.
        Ty::Adt(_) => Ok((size_of(item, key) as u64, USER_KIND)),
        other => Err(format!(
            "a map keyed by `{}`: the type checker admits an integer, a `bool`, a `char`, a `&str`, a `String` or a `&String`",
            other.name()
        )),
    }
}

/// The map's block pointer out of its one-word struct value.
fn block_of(
    item: &CodegenItem<'_>,
    ty: Ty,
    value: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let adt_ty = item.llvm(ty);
    let block = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} {}, 0\n", block, adt_ty, value), ir); };
    Ok(block)
}

/// One operand as a value, plus the address it is read at: the runtime takes
/// keys and values by address, so a value is stored into a slot of its own.
fn address_of(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty), String> {
    let (value, ty) = value_of(item, operand, temps, ir)?;
    let slot = temps.slot(&item.llvm(ty));
    { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(ty), value, slot, align_of(item, ty)), ir); };
    Ok((format!("%{slot}"), ty))
}

/// A lookup's key as an address: `&K` is already an address for a scalar
/// key; a `&str` borrowed from a `String` key arrives as the pair a slot
/// holds, which is stored first.
fn key_address(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (value, ty) = value_of(item, operand, temps, ir)?;
    match ty {
        Ty::PrimRef { .. } | Ty::Ref { .. } => Ok(value),
        _ => {
            let slot = temps.slot(&item.llvm(ty));
            { crate::text::w(format_args!("  store {} {}, ptr %{}, align {}\n", item.llvm(ty), value, slot, align_of(item, ty)), ir); };
            Ok(format!("%{slot}"))
        }
    }
}

/// The block behind a place: a receiver that is a local, a field of one, or a
/// reference to either. The runtime takes the block the struct holds, so the
/// place's own projections are what find the struct — `&BTreeSet` and
/// `&mut BTreeMap` are both a pointer to one, and a method called through
/// either is the same table.
pub(crate) fn block_of_place(
    item: &CodegenItem<'_>,
    place: &Place,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, Ty), String> {
    let (pointer, ty) = crate::place_address(item, place, temps, ir)?;
    let value = temps.next();
    { crate::text::w(format_args!("  %{} = load {}, ptr {}\n", value, item.llvm(ty), pointer), ir); };
    let block = temps.next();
    { crate::text::w(format_args!("  %{} = extractvalue {} %{}, 0\n", block, item.llvm(ty), value), ir); };
    Ok((block, ty))
}

/// The values of the destination a colliding key will overwrite: the source's
/// keys are probed against the destination before the merge, and a hit's old
/// value has its glue run before the runtime replaces it with the source's
/// value.
fn emit_append_value_drops(
    item: &CodegenItem<'_>,
    value_ty: Ty,
    src_block: &str,
    dst_block: &str,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut crate::Glues,
) -> Result<(), String> {
    let len = temps.next();
    let cursor_slot = temps.slot("i64");
    let cursor = irwrite::ssa(&cursor_slot);
    let head = temps.next();
    let body = temps.next();
    let at = temps.next();
    let has = temps.next();
    let key = temps.next();
    let old = temps.next();
    let hit = temps.next();
    let drop = temps.next();
    let step = temps.next();
    let next = temps.next();
    let done = temps.next();
    { crate::text::w(format_args!(
        "  %{len} = call i64 @busty_btree_len(ptr noundef %{src_block})\n  store i64 0, ptr %{cursor_slot}\n  br label %{head}\n{head}:\n  %{at} = load i64, ptr {cursor}\n  %{has} = icmp ult i64 %{at}, %{len}\n  br i1 %{has}, label %{body}, label %{done}\n{body}:\n  %{key} = call ptr @busty_btree_key_at(ptr noundef %{src_block}, i64 %{at})\n  %{old} = call ptr @busty_btree_get(ptr noundef %{dst_block}, ptr noundef %{key})\n  %{hit} = icmp ne ptr %{old}, null\n  br i1 %{hit}, label %{drop}, label %{step}\n{drop}:\n"
    ), ir); };
    crate::emit_drop(item, value_ty, irwrite::ssa(&old), temps, ir, glues)?;
    { crate::text::w(format_args!("  br label %{step}\n{step}:\n  %{next} = add i64 %{at}, 1\n  store i64 %{next}, ptr %{cursor_slot}\n  br label %{head}\n{done}:\n"), ir); };
    Ok(())
}

/// `map.append(&mut other)`: the source's sorted columns merged into the
/// destination, the source left empty. A value that owns a buffer is dropped
/// here for a key the destination already holds — the runtime knows a value's
/// width, never its glue — and the runtime then overwrites the slot with the
/// source's value.
pub fn emit_append(
    item: &CodegenItem<'_>,
    map: &Place,
    other: &Place,
    _dest: Local,
    _dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut crate::Glues,
) -> Result<(), String> {
    let (dst_block, map_ty) = block_of_place(item, map, temps, ir)?;
    let (src_block, _) = block_of_place(item, other, temps, ir)?;
    let (_key_ty, value_ty) = map_parts(item, map_ty)?;
    if crate::sequence_element_glue(item, value_ty) {
        emit_append_value_drops(item, value_ty, &src_block, &dst_block, temps, ir, glues)?;
    }
    { crate::text::w(format_args!("  call void @busty_btree_append(ptr noundef %{dst_block}, ptr noundef %{src_block})\n"), ir); };
    Ok(())
}

/// Emit one `BTreeMap` or `BTreeSet` operation. `dest_ty` is the answer's type:
/// an `Option<V>` for `insert`/`remove`, an `Option<&V>` for `get`, a `bool`
/// for `contains_key`, a `usize` for `len`, the entry struct for `entry`, and a
/// `&V` for `or_insert`. `map` is the receiver's place for the operations that
/// name one — every operation but `new`, whose answer is the map, and `len`
/// and the iteration steps, which take the map value.
pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    map: Option<&Place>,
    args: &[Operand],
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
    glues: &mut crate::Glues,
) -> Result<(), String> {
    let place_shaped = matches!(
        intrinsic,
        Intrinsic::BTreeInsert
            | Intrinsic::BTreeGet
            | Intrinsic::BTreeContains
            | Intrinsic::BTreeRemove
            | Intrinsic::BTreeSetInsert
            | Intrinsic::BTreeSetContains
            | Intrinsic::BTreeSetRemove
            | Intrinsic::BTreeClear
    );
    let value_shaped = matches!(intrinsic, Intrinsic::BTreeBound | Intrinsic::BTreeReleaseBound);
    let (map_ty, block) = if value_shaped {
        let (map_value, ty) = value_of(item, &args[0], temps, ir)?;
        let block = block_of(item, ty, &map_value, temps, ir)?;
        (ty, Some(block))
    } else if place_shaped {
        let Some(place) = map else {
            return Err(format!("{intrinsic:?}, whose map place did not arrive"));
        };
        let (block, ty) = block_of_place(item, place, temps, ir)?;
        (ty, Some(block))
    } else if matches!(intrinsic, Intrinsic::BTreeNew) {
        (dest_ty, None)
    } else {
        let (map_value, ty) = value_of(item, &args[0], temps, ir)?;
        let block = block_of(item, ty, &map_value, temps, ir)?;
        (ty, Some(block))
    };
    // `BTreeNew` is the one arm that builds its block rather than reading one.
    let block = match block {
        Some(block) => block,
        None if matches!(intrinsic, Intrinsic::BTreeNew) => String::new(),
        None => return Err(format!("{intrinsic:?}, whose map place did not arrive")),
    };
    let (key_ty, value_ty) = map_parts(item, map_ty)?;
    let (ksize, kind) = key_shape(item, key_ty)?;
    let vsize = size_of(item, value_ty) as u64;
    let store_result = |ir: &mut String, ty: &str, value: &str| {
        { crate::text::w(format_args!("  store {} {}, ptr %l{}\n", ty, value, dest.0), ir); };
    };
    match intrinsic {
        Intrinsic::BTreeNew => {
            // A `String` key's buffer is the table's: it is given back when the
            // key is replaced, removed, cleared or freed. A `&str` key borrows
            // what someone else owns, so its table owns nothing.
            let owned = u64::from(key_is_owned(key_ty));
            let block = temps.next();
            // A key of this crate's own type carries its comparator as the
            // constructor's one operand — the address the caller took, which the
            // table calls on both operands of every comparison it makes.
            let comparator = match args.first() {
                Some(Operand::FnAddr(cmp)) => {
                    Some(format!("ptr @{}", item.symbol_at(*cmp)))
                }
                _ => None,
            };
            match comparator {
                Some(name) => { crate::text::w(format_args!("  %{} = call ptr @busty_btree_new_with_cmp(i64 {}, i64 {}, i64 {}, i64 {}, {})\n", block, ksize, vsize, kind, owned, name), ir); },
                None => { crate::text::w(format_args!("  %{} = call ptr @busty_btree_new(i64 {}, i64 {}, i64 {}, i64 {})\n", block, ksize, vsize, kind, owned), ir); },
            }
            let adt_ty = item.llvm(dest_ty);
            let value = temps.next();
            { crate::text::w(format_args!("  %{} = insertvalue {} undef, ptr %{}, 0\n", value, adt_ty, block), ir); };
            store_result(ir, &adt_ty, &format!("%{value}"));
        }
        Intrinsic::BTreeInsert => {
            let (key_addr, _) = address_of(item, &args[0], temps, ir)?;
            let (value_addr, _) = address_of(item, &args[1], temps, ir)?;
            let old = temps.slot(&item.llvm(value_ty));
            let replaced = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_btree_insert(ptr noundef %{}, ptr noundef {}, ptr noundef {}, ptr noundef %{})\n", replaced, block, key_addr, value_addr, old), ir); };
            // The answer is `Option<V>`: the tag is the runtime's 1, the
            // payload the replaced value the runtime wrote out.
            let old_value = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", old_value, item.llvm(value_ty), old), ir); };
            store_option_value(
                item,
                dest,
                dest_ty,
                value_ty,
                &format!("%{replaced}"),
                &irwrite::ssa(&old_value),
                temps,
                ir,
            );
        }
        Intrinsic::BTreeGet => {
            let key_addr = key_address(item, &args[0], temps, ir)?;
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @busty_btree_get(ptr noundef %{}, ptr noundef {})\n", at, block, key_addr), ir); };
            // `Option<&V>` is the reference: the runtime's null answer *is* `None`,
            // and a hit is the address it wrote.
            let dest_ty_text = item.llvm(dest_ty);
            store_result(ir, &dest_ty_text, &irwrite::ssa(&at));
        }
        Intrinsic::BTreeContains => {
            let key_addr = key_address(item, &args[0], temps, ir)?;
            let hit = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_btree_contains(ptr noundef %{}, ptr noundef {})\n", hit, block, key_addr), ir); };
            let present = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", present, hit), ir); };
            store_result(ir, "i1", &format!("%{present}"));
        }
        Intrinsic::BTreeRemove => {
            let key_addr = key_address(item, &args[0], temps, ir)?;
            let old = temps.slot(&item.llvm(value_ty));
            let taken = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_btree_remove(ptr noundef %{}, ptr noundef {}, ptr noundef %{})\n", taken, block, key_addr, old), ir); };
            let old_value = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", old_value, item.llvm(value_ty), old), ir); };
            store_option_value(
                item,
                dest,
                dest_ty,
                value_ty,
                &format!("%{taken}"),
                &irwrite::ssa(&old_value),
                temps,
                ir,
            );
        }
        Intrinsic::BTreeLen => {
            let len = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @busty_btree_len(ptr noundef %{})\n", len, block), ir); };
            store_result(ir, "i64", &format!("%{len}"));
        }
        // A set's three operations are the map's with no value: `insert`
        // answers whether the key was already there (1) inverted into rustc's
        // "was it new", and `clear` forgets the length without giving the
        // buffer back, as rustc's keeps its allocation.
        Intrinsic::BTreeSetInsert => {
            let key_addr = key_address(item, &args[0], temps, ir)?;
            let present = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_btree_insert(ptr noundef %{}, ptr noundef {}, ptr noundef {}, ptr null)\n", present, block, key_addr, key_addr), ir); };
            let fresh = temps.next();
            { crate::text::w(format_args!("  %{} = icmp eq i32 %{}, 0\n", fresh, present), ir); };
            store_result(ir, "i1", &format!("%{fresh}"));
        }
        Intrinsic::BTreeSetContains => {
            let key_addr = key_address(item, &args[0], temps, ir)?;
            let hit = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_btree_contains(ptr noundef %{}, ptr noundef {})\n", hit, block, key_addr), ir); };
            let present = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", present, hit), ir); };
            store_result(ir, "i1", &format!("%{present}"));
        }
        Intrinsic::BTreeSetRemove => {
            let key_addr = key_address(item, &args[0], temps, ir)?;
            let taken = temps.next();
            { crate::text::w(format_args!("  %{} = call i32 @busty_btree_remove(ptr noundef %{}, ptr noundef {}, ptr null)\n", taken, block, key_addr), ir); };
            let present = temps.next();
            { crate::text::w(format_args!("  %{} = icmp ne i32 %{}, 0\n", present, taken), ir); };
            store_result(ir, "i1", &format!("%{present}"));
        }
        Intrinsic::BTreeClear => {
            // `clear` is a drop, and the table gives back the keys it owned and
            // the blocks it held — but a value that owns a buffer is released
            // through its own glue, which is this module's knowledge and not the
            // runtime's, so it runs here first.
            let (_, value_ty) = map_parts(item, map_ty)?;
            crate::emit_btree_value_drops(item, value_ty, &format!("%{block}"), temps, ir, glues)?;
            { crate::text::w(format_args!("  call void @busty_btree_clear(ptr noundef %{})\n", block), ir); };
        }
        // `key` is the bound's key by value, and `after` is 1 for the exclusive
        // end (`a..b`) and 0 for the inclusive one (`a..=b`) of an upper bound;
        // a lower bound always passes 0.
        Intrinsic::BTreeReleaseBound => {
            let key_addr = key_address(item, &args[1], temps, ir)?;
            { crate::text::w(format_args!("  call void @busty_btree_release_bound(ptr noundef %{}, ptr noundef {})\n", block, key_addr), ir); };
        }
        Intrinsic::BTreeBound => {
            let key_addr = key_address(item, &args[1], temps, ir)?;
            let (after, _) = value_of(item, &args[2], temps, ir)?;
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = call i64 @busty_btree_bound(ptr noundef %{}, ptr noundef {}, i64 {})\n", at, block, key_addr, after), ir); };
            store_result(ir, "i64", &format!("%{at}"));
        }
        Intrinsic::BTreeKeyAt | Intrinsic::BTreeValAt => {
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let symbol = if matches!(intrinsic, Intrinsic::BTreeKeyAt) {
                "busty_btree_key_at"
            } else {
                "busty_btree_val_at"
            };
            let at = temps.next();
            { crate::text::w(format_args!("  %{} = call ptr @{}(ptr noundef %{}, i64 {})\n", at, symbol, block, index), ir); };
            // The loop binds a reference: the address the runtime answers is
            // the borrow itself for a scalar key or value, and a loaded
            // value for a text key — the loop's binding type says which. A
            // `&String` key's slot holds the address of the text, so the two
            // words are read through it: the binding is the same `&str` view a
            // `String` key's is, and rustc's `&&String` is the reference this
            // build does not carry.
            let through_pointer = matches!(intrinsic, Intrinsic::BTreeKeyAt) && kind == TEXT_REF_KIND;
            match dest_ty {
                Ty::Str => {
                    let base = if through_pointer {
                        let pointed = temps.next();
                        { crate::text::w(format_args!("  %{} = load ptr, ptr %{}\n", pointed, at), ir); };
                        pointed
                    } else {
                        at
                    };
                    let loaded = temps.next();
                    crate::text::w(format_args!("  %{loaded} = load {{ ptr, i64 }}, ptr %{base}\n"), ir);
                    store_result(ir, "{ ptr, i64 }", &format!("%{loaded}"));
                }
                Ty::String => {
                    let loaded = temps.next();
                    crate::text::w(format_args!("  %{loaded} = load {{ ptr, i64, i64 }}, ptr %{at}\n"), ir);
                    store_result(ir, "{ ptr, i64, i64 }", &format!("%{loaded}"));
                }
                _ => {
                    store_result(ir, "ptr", &format!("%{at}"));
                }
            }
        }
        // A by-value walk takes the key out of the table: the runtime copies the
        // slot's bytes into the caller's and forgets a buffer the table owned, so
        // the table's own free cannot give back what the binding now holds. The
        // slot is the width the table stores (a text key's two words, not the
        // three a `String` value has); a `String` binding is read back with the
        // capacity a moved-out key has, which is its length.
        Intrinsic::BTreeKeyTake => {
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let key_ty = map_parts(item, map_ty)?.0;
            let (ksize, _) = key_shape(item, key_ty)?;
            if ksize as u64 != size_of(item, match dest_ty {
                Ty::String => Ty::Str,
                other => other,
            }) {
                return Err(format!("a key taken out of a table at width {ksize}, which is not the binding's"));
            }
            let slot_ty = match dest_ty {
                Ty::String => "{ ptr, i64 }".to_owned(),
                other => item.llvm(other),
            };
            let slot = temps.slot(&slot_ty);
            { crate::text::w(format_args!("  call void @busty_btree_take_key(ptr noundef %{}, i64 {}, ptr noundef %{})\n", block, index, slot), ir); };
            match dest_ty {
                Ty::String => {
                    let raw = temps.next();
                    crate::text::w(format_args!("  %{raw} = load {{ ptr, i64 }}, ptr %{slot}\n"), ir);
                    let pointer = temps.next();
                    crate::text::w(format_args!("  %{pointer} = extractvalue {{ ptr, i64 }} %{raw}, 0\n"), ir);
                    let length = temps.next();
                    crate::text::w(format_args!("  %{length} = extractvalue {{ ptr, i64 }} %{raw}, 1\n"), ir);
                    let mut value = format!("undef");
                    for (at, word) in [pointer, length.clone(), length].into_iter().enumerate() {
                        let spelled = if at == 0 { "ptr" } else { "i64" };
                        let next = temps.next();
                        crate::text::w(format_args!("  %{next} = insertvalue {{ ptr, i64, i64 }} {value}, {spelled} %{word}, {at}\n"), ir);
                        value = format!("%{next}");
                    }
                    store_result(ir, "{ ptr, i64, i64 }", &value);
                }
                other => {
                    let loaded = temps.next();
                    { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", loaded, item.llvm(other), slot), ir); };
                    store_result(ir, &item.llvm(other), &format!("%{loaded}"));
                }
            }
        }
        // A value taken out of the table for a by-value walk. A value column owns
        // nothing, so the copy is the whole of what the binding takes and the
        // table's own free overtakes no buffer.
        Intrinsic::BTreeValTake => {
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let value_ty = map_parts(item, map_ty)?.1;
            if size_of(item, value_ty) != size_of(item, dest_ty) {
                return Err(format!("a value taken out of a table at a width that is not the binding's"));
            }
            let slot = temps.slot(&item.llvm(dest_ty));
            { crate::text::w(format_args!("  call void @busty_btree_take_val(ptr noundef %{}, i64 {}, ptr noundef %{})\n", block, index, slot), ir); };
            // The binding is the value's owner now, so the column's slot gives it
            // up: a value that owns a buffer would otherwise be freed twice, once
            // by the walk that took it and once by the table's own release.
            if crate::sequence_element_glue(item, value_ty) {
                let at = temps.next();
                { crate::text::w(format_args!("  %{} = call ptr @busty_btree_val_at(ptr noundef %{}, i64 {})\n", at, block, index), ir); };
                { crate::text::w(format_args!("  store {} zeroinitializer, ptr %{}, align {}\n", item.llvm(value_ty), at, align_of(item, value_ty)), ir); };
            }
            let loaded = temps.next();
            { crate::text::w(format_args!("  %{} = load {}, ptr %{}\n", loaded, item.llvm(dest_ty), slot), ir); };
            store_result(ir, &item.llvm(dest_ty), &format!("%{loaded}"));
        }
        _ => return Err(format!("{intrinsic:?}, which is not a `BTreeMap` operation")),
    }
    Ok(())
}
