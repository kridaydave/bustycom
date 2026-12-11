//! The `BTreeMap` table's calls.
//!
//! The table itself is in `std_runtime.c`: a sorted array, ordered by the
//! key's bytes for a scalar width (with the sign bit flipped for a signed
//! key, which is what makes the byte order the value order) and by content
//! for a `&str`/`String` key. What this module decides is what the runtime
//! cannot: how wide a key and a value are here, which entry point an
//! operation is, and the shape of the answer — an `Option<&V>`, an
//! `Option<V>`, a reference, an entry value.
//!
//! A lookup takes the key by the value the checker checked: for a scalar key
//! that is `&K` (the same shape the hash table's `key_address` reads), and
//! for a text key it is a `&str` borrowed from the `String` — the checker
//! hands lookups a `&str` there, and the runtime hashes and compares the
//! content the same way.

use busty_mir::{Local, Operand};
use busty_store::{BuiltinKind, Intrinsic, Ty};

use crate::{align_of, size_of, value_of, CodegenItem, TempCounter};

/// The runtime functions a module that names a `BTreeMap` declares.
pub const DECLARATIONS: [&'static str; 9] = [
    "declare ptr @busty_btree_new(i64 noundef, i64 noundef, i64 noundef)",
    "declare i32 @busty_btree_insert(ptr noundef, ptr noundef, ptr noundef, ptr noundef)",
    "declare ptr @busty_btree_get(ptr noundef, ptr noundef)",
    "declare i32 @busty_btree_contains(ptr noundef, ptr noundef)",
    "declare i32 @busty_btree_remove(ptr noundef, ptr noundef, ptr noundef)",
    "declare i64 @busty_btree_len(ptr noundef)",
    "declare ptr @busty_btree_key_at(ptr noundef, i64 noundef)",
    "declare ptr @busty_btree_val_at(ptr noundef, i64 noundef)",
    "declare void @busty_btree_free(ptr noundef)",
];

pub fn is_btree(intrinsic: Intrinsic) -> bool {
    intrinsic.is_btree()
}

pub fn is_btree_adt(item: &CodegenItem<'_>, def: busty_store::DefId) -> bool {
    item.builtin.iter().any(|row| row.def == def && row.kind == BuiltinKind::BTreeMap)
}

/// The key's and value's types behind a `BTreeMap<K, V>`.
fn map_parts(item: &CodegenItem<'_>, ty: Ty) -> Result<(Ty, Ty), String> {
    let Ty::Adt(def) = ty else {
        return Err(format!("a map operation over `{}`, which is not a map", ty.name()));
    };
    let row = item.builtin.iter().find(|row| row.def == def && row.kind == BuiltinKind::BTreeMap);
    let Some(row) = row else {
        return Err("a map operation over a type that is not the prelude's `BTreeMap`".to_owned());
    };
    match (row.args.first().copied(), row.args.get(1).copied()) {
        (Some(key), Some(value)) => Ok((key, value)),
        _ => Err("a map instantiation with no key or no value".to_owned()),
    }
}

/// Widths for the runtime: the key's slot width (its layout size; a `&str`
/// key's two words) and its `kind` code — 0 for a text key, the scalar width
/// otherwise, with the top bit set for a signed key.
fn key_shape(key: Ty) -> Result<(u64, u64), String> {
    match key {
        Ty::Str | Ty::String => Ok((16, 0)),
        Ty::Bool => Ok((1, 1)),
        Ty::Char => Ok((4, 4)),
        Ty::Int(int) => {
            let width = u64::from(int.bits() / 8);
            let kind = if int.signed() { width | 0x80 } else { width };
            Ok((width, kind))
        }
        other => Err(format!(
            "a map keyed by `{}`: the type checker admits an integer, a `bool`, a `char`, a `&str` or a `String`",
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
    ir.push_str(&format!("  %{block} = extractvalue {adt_ty} {value}, 0\n"));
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
    ir.push_str(&format!("  store {} {value}, ptr %{slot}, align {}\n", item.llvm(ty), align_of(item, ty)));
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
            ir.push_str(&format!("  store {} {value}, ptr %{slot}, align {}\n", item.llvm(ty), align_of(item, ty)));
            Ok(format!("%{slot}"))
        }
    }
}

/// Emit one `BTreeMap` operation. `dest_ty` is the answer's type: an
/// `Option<V>` for `insert`/`remove`, an `Option<&V>` for `get`, a `bool`
/// for `contains_key`, a `usize` for `len`, the entry struct for `entry`,
/// and a `&V` for `or_insert`.
pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    args: &[Operand],
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    // The map type comes from the first argument's place type for the
    // place-shaped operations; the rvalue carries the map as an operand
    // whose type is the map's. For `len`/`iter` the operand is the map
    // value itself.
    let map_ty = match intrinsic {
        Intrinsic::BTreeNew => dest_ty,
        _ => {
            let (_, ty) = value_of(item, &args[0], temps, ir)?;
            ty
        }
    };
    let (key_ty, value_ty) = map_parts(item, map_ty)?;
    let (ksize, kind) = key_shape(key_ty)?;
    let vsize = size_of(item, value_ty) as u64;
    let store_result = |ir: &mut String, ty: &str, value: &str| {
        ir.push_str(&format!("  store {ty} {value}, ptr %l{}\n", dest.0));
    };
    match intrinsic {
        Intrinsic::BTreeNew => {
            let block = temps.next();
            ir.push_str(&format!("  %{block} = call ptr @busty_btree_new(i64 {ksize}, i64 {vsize}, i64 {kind})\n"));
            let adt_ty = item.llvm(dest_ty);
            let value = temps.next();
            ir.push_str(&format!("  %{value} = insertvalue {adt_ty} undef, ptr %{block}, 0\n"));
            store_result(ir, &adt_ty, &format!("%{value}"));
        }
        Intrinsic::BTreeInsert => {
            let (map_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, map_ty, &map_value, temps, ir)?;
            let (key_addr, _) = address_of(item, &args[1], temps, ir)?;
            let (value_addr, _) = address_of(item, &args[2], temps, ir)?;
            let old = temps.slot(&item.llvm(value_ty));
            let replaced = temps.next();
            ir.push_str(&format!(
                "  %{replaced} = call i32 @busty_btree_insert(ptr noundef %{block}, ptr noundef {key_addr}, ptr noundef {value_addr}, ptr noundef %{old})\n"
            ));
            // The answer is `Option<V>`: the tag is the runtime's 1, the
            // payload the replaced value the runtime wrote out.
            let dest_ty_text = item.llvm(dest_ty);
            let present = temps.next();
            ir.push_str(&format!("  %{present} = icmp ne i32 %{replaced}, 0\n"));
            let old_value = temps.next();
            ir.push_str(&format!("  %{old_value} = load {}, ptr %{old}\n", item.llvm(value_ty)));
            let tagged = temps.next();
            ir.push_str(&format!(
                "  %{tagged} = insertvalue {dest_ty_text} undef, i1 %{present}, 0\n"
            ));
            let with_payload = temps.next();
            ir.push_str(&format!(
                "  %{with_payload} = insertvalue {dest_ty_text} %{tagged}, {} %{old_value}, 1\n",
                item.llvm(value_ty)
            ));
            store_result(ir, &dest_ty_text, &format!("%{with_payload}"));
        }
        Intrinsic::BTreeGet => {
            let (map_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, map_ty, &map_value, temps, ir)?;
            let key_addr = key_address(item, &args[1], temps, ir)?;
            let at = temps.next();
            ir.push_str(&format!("  %{at} = call ptr @busty_btree_get(ptr noundef %{block}, ptr noundef {key_addr})\n"));
            // `Option<&V>`: `OptRef` is `{ i1, ptr }`.
            let dest_ty_text = item.llvm(dest_ty);
            let present = temps.next();
            ir.push_str(&format!("  %{present} = icmp ne ptr %{at}, null\n"));
            let tagged = temps.next();
            ir.push_str(&format!("  %{tagged} = insertvalue {dest_ty_text} undef, i1 %{present}, 0\n"));
            let with_payload = temps.next();
            ir.push_str(&format!("  %{with_payload} = insertvalue {dest_ty_text} %{tagged}, ptr %{at}, 1\n"));
            store_result(ir, &dest_ty_text, &format!("%{with_payload}"));
        }
        Intrinsic::BTreeContains => {
            let (map_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, map_ty, &map_value, temps, ir)?;
            let key_addr = key_address(item, &args[1], temps, ir)?;
            let hit = temps.next();
            ir.push_str(&format!("  %{hit} = call i32 @busty_btree_contains(ptr noundef %{block}, ptr noundef {key_addr})\n"));
            let present = temps.next();
            ir.push_str(&format!("  %{present} = icmp ne i32 %{hit}, 0\n"));
            store_result(ir, "i1", &format!("%{present}"));
        }
        Intrinsic::BTreeRemove => {
            let (map_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, map_ty, &map_value, temps, ir)?;
            let key_addr = key_address(item, &args[1], temps, ir)?;
            let old = temps.slot(&item.llvm(value_ty));
            let taken = temps.next();
            ir.push_str(&format!(
                "  %{taken} = call i32 @busty_btree_remove(ptr noundef %{block}, ptr noundef {key_addr}, ptr noundef %{old})\n"
            ));
            let dest_ty_text = item.llvm(dest_ty);
            let present = temps.next();
            ir.push_str(&format!("  %{present} = icmp ne i32 %{taken}, 0\n"));
            let old_value = temps.next();
            ir.push_str(&format!("  %{old_value} = load {}, ptr %{old}\n", item.llvm(value_ty)));
            let tagged = temps.next();
            ir.push_str(&format!("  %{tagged} = insertvalue {dest_ty_text} undef, i1 %{present}, 0\n"));
            let with_payload = temps.next();
            ir.push_str(&format!(
                "  %{with_payload} = insertvalue {dest_ty_text} %{tagged}, {} %{old_value}, 1\n",
                item.llvm(value_ty)
            ));
            store_result(ir, &dest_ty_text, &format!("%{with_payload}"));
        }
        Intrinsic::BTreeLen => {
            let (map_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, map_ty, &map_value, temps, ir)?;
            let len = temps.next();
            ir.push_str(&format!("  %{len} = call i64 @busty_btree_len(ptr noundef %{block})\n"));
            store_result(ir, "i64", &format!("%{len}"));
        }
        Intrinsic::BTreeKeyAt | Intrinsic::BTreeValAt => {
            let (map_value, _) = value_of(item, &args[0], temps, ir)?;
            let block = block_of(item, map_ty, &map_value, temps, ir)?;
            let (index, _) = value_of(item, &args[1], temps, ir)?;
            let symbol = if matches!(intrinsic, Intrinsic::BTreeKeyAt) {
                "busty_btree_key_at"
            } else {
                "busty_btree_val_at"
            };
            let at = temps.next();
            ir.push_str(&format!("  %{at} = call ptr @{symbol}(ptr noundef %{block}, i64 {index})\n"));
            // The loop binds a reference: the address the runtime answers is
            // the borrow itself for a scalar key or value, and a loaded
            // value for a text key — the loop's binding type says which.
            match dest_ty {
                Ty::Str => {
                    let loaded = temps.next();
                    ir.push_str(&format!("  %{loaded} = load {{ ptr, i64 }}, ptr %{at}\n"));
                    store_result(ir, "{ ptr, i64 }", &format!("%{loaded}"));
                }
                Ty::String => {
                    let loaded = temps.next();
                    ir.push_str(&format!("  %{loaded} = load {{ ptr, i64, i64 }}, ptr %{at}\n"));
                    store_result(ir, "{ ptr, i64, i64 }", &format!("%{loaded}"));
                }
                _ => {
                    store_result(ir, "ptr", &format!("%{at}"));
                }
            }
        }
        _ => return Err(format!("{intrinsic:?}, which is not a `BTreeMap` operation")),
    }
    Ok(())
}
