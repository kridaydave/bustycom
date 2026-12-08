//! The kernel calls the prelude's declared routines stand for.
//!
//! Each [`Intrinsic`] is lowered here to the libc call it means — `open`, `read`,
//! `write`, `lseek`, `stat`, `mkdir`, `unlink`, `opendir`, `readdir` — and to the
//! value MIR asked for: a file descriptor, a byte count, a status the caller wraps
//! in a `Result`. Nothing here decides whether a call failed: that is MIR's job,
//! which reads the `-1` this layer returns and builds the error variant.
//!
//! Two conventions are load-bearing:
//!
//! - **A failing call returns `-1`.** `stat` and `mkdir` return `0` on success
//!   rather than a positive value, so their success is reported as `0` and their
//!   failure as `-1`, which is the one shape MIR tests.
//! - **`errno` is read in the block that failed.** `__errno_location()` is called
//!   immediately after the operation, with no other call between them, so the
//!   value `OsErrorKind` maps is this operation's own.

use busty_mir::{Local, Operand};
use busty_store::{Intrinsic, Ty};

use crate::operand_ty;

use crate::{CodegenItem, TempCounter, value_of};

/// The libc functions one intrinsic's emission calls. The caller declares each of
/// these exactly once, in the module that uses it.
pub fn declarations(intrinsic: Intrinsic) -> &'static [&'static str] {
    match intrinsic {
        // The `core::fmt` leaves are emitted as helpers beside the module, not
        // called through a libc symbol.
        Intrinsic::Open
        | Intrinsic::Take
        | Intrinsic::TakeString
        | Intrinsic::Append
        | Intrinsic::Flush
        | Intrinsic::WriteStr
        | Intrinsic::WriteInt
        | Intrinsic::WriteUint
        | Intrinsic::WriteBool
        | Intrinsic::WriteStrDebug
        | Intrinsic::WriteString
        | Intrinsic::WriteStringDebug
        | Intrinsic::Exit => &[],
        Intrinsic::FsMetadata => &["stat", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FsCreateDirAll => &["mkdir", "llvm.memcpy", "llvm.umin", "__errno_location"],
        Intrinsic::FsRemoveFile => &["unlink", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FsWrite => &["open", "write", "close", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FsReadDir => &["opendir", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FileOpen | Intrinsic::FileCreate => &["open", "llvm.memcpy", "llvm.umin"],
        Intrinsic::FileRead => &["read"],
        Intrinsic::FileWrite => &["write"],
        Intrinsic::FileSeek => &["lseek"],
        Intrinsic::MetadataLen | Intrinsic::MetadataIsFile | Intrinsic::MetadataIsDir => &[],
        Intrinsic::DirEntryFileName => &["strlen"],
        Intrinsic::ReadDirNext => &["readdir", "llvm.memcpy", "strlen", "__errno_location"],
        Intrinsic::StrFromUtf8 => &[],
        Intrinsic::EnvVar => &["getenv", "strlen"],
        Intrinsic::OsErrorKind => &["__errno_location"],
        Intrinsic::ErrorKindOf | Intrinsic::Utf8ValidUpTo => &[],
        // The `HashMap` table's calls are the map runtime's own, declared where
        // they are emitted.
        Intrinsic::MapNew
        | Intrinsic::MapInsert
        | Intrinsic::MapGet
        | Intrinsic::MapGetMut
        | Intrinsic::MapContains
        | Intrinsic::MapRemove
        | Intrinsic::MapLen
        | Intrinsic::MapEntry
        | Intrinsic::MapOrInsert
        | Intrinsic::MapNext
        | Intrinsic::MapKeyAt
        | Intrinsic::MapValAt => &[],
    }
}

/// `O_RDONLY` and `O_WRONLY|O_CREAT|O_TRUNC` on every Linux target this build
/// runs on, and the file mode a created file is given (`0o666`, which `umask`
/// narrows — the same rule `fs::File::create` follows).
const O_RDONLY: i64 = 0;
const O_CREAT_TRUNC: i64 = 0o1 | 0o100 | 0o1000;
const CREATE_MODE: i64 = 0o666;
const DIR_MODE: i64 = 0o777;

/// The stack buffer a path is copied into, NUL-terminated: `PATH_MAX` on Linux.
const PATH_BUF: u64 = 4096;

pub fn emit(
    item: &CodegenItem<'_>,
    intrinsic: Intrinsic,
    args: &[Operand],
    dest: Local,
    dest_ty: Ty,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(), String> {
    match intrinsic {
        // A `core::fmt` leaf is lowered by the caller, not here: this module is
        // the kernel's own surface.
        Intrinsic::Open
        | Intrinsic::Take
        | Intrinsic::TakeString
        | Intrinsic::Append
        | Intrinsic::Flush
        | Intrinsic::WriteStr
        | Intrinsic::WriteInt
        | Intrinsic::WriteUint
        | Intrinsic::WriteBool
        | Intrinsic::WriteStrDebug
        | Intrinsic::WriteString
        | Intrinsic::WriteStringDebug
        | Intrinsic::Exit => Err(format!("{intrinsic:?}, which is a `core::fmt` leaf and not a kernel call")),
        // The map table's calls are `hashmap`'s, and the caller dispatches them
        // there: no map operation is a kernel call.
        Intrinsic::MapNew
        | Intrinsic::MapInsert
        | Intrinsic::MapGet
        | Intrinsic::MapGetMut
        | Intrinsic::MapContains
        | Intrinsic::MapRemove
        | Intrinsic::MapLen
        | Intrinsic::MapEntry
        | Intrinsic::MapOrInsert
        | Intrinsic::MapNext
        | Intrinsic::MapKeyAt
        | Intrinsic::MapValAt => Err(format!("{intrinsic:?}, which is a map operation and not a kernel call")),
        Intrinsic::FsMetadata => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let out = pointer_arg(item, args, 1, temps, ir)?;
            let scratch = temps.slot(&format!("[{} x i8]", 144));
            ir.push_str(&format!("  store [144 x i8] zeroinitializer, ptr %{scratch}\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @stat(ptr {path}, ptr %{scratch})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp eq i32 %{status}, 0\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
            // st_mode at 24 and st_size at 48 in glibc's `struct stat` on x86_64:
            // the two fields `Metadata` carries, copied out of the scratch buffer.
            let mode_at = temps.next();
            ir.push_str(&format!("  %{mode_at} = getelementptr [144 x i8], ptr %{scratch}, i64 0, i64 24\n"));
            let mode = temps.next();
            ir.push_str(&format!("  %{mode} = load i32, ptr %{mode_at}\n"));
            let size_at = temps.next();
            ir.push_str(&format!("  %{size_at} = getelementptr [144 x i8], ptr %{scratch}, i64 0, i64 48\n"));
            let size = temps.next();
            ir.push_str(&format!("  %{size} = load i64, ptr %{size_at}\n"));
            // The `Metadata` the call was handed is the one `stat`'s two fields are
            // copied into; its type is the reference the caller passed.
            let metadata = operand_ty(item, &args[1]).ok_or("a metadata destination with no type")?;
            let (len_slot, mode_slot) =
                (field_pointer(item, metadata, 0, &out, temps, ir)?, field_pointer(item, metadata, 1, &out, temps, ir)?);
            ir.push_str(&format!("  store i64 %{size}, ptr {len_slot}\n"));
            ir.push_str(&format!("  store i32 %{mode}, ptr {mode_slot}\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsCreateDirAll => {
            // The walk needs its own writable buffer, and its length is the one
            // `c_path` clamped: the copy and the walk stop at the same bound, so a
            // path longer than the buffer is cut, never overrun.
            let (source, clamped) = c_path(item, args, 0, temps, ir)?;
            let buffer = temps.slot(&format!("[{} x i8]", PATH_BUF));
            let base = temps.next();
            ir.push_str(&format!("  %{base} = getelementptr inbounds [{} x i8], ptr %{buffer}, i64 0, i64 0\n", PATH_BUF));
            ir.push_str(&format!("  call void @llvm.memcpy.p0.p0.i64(ptr %{base}, ptr {source}, i64 {clamped}, i1 false)\n"));
            let end = temps.next();
            ir.push_str(&format!("  %{end} = getelementptr i8, ptr %{base}, i64 {clamped}\n"));
            ir.push_str(&format!("  store i8 0, ptr %{end}\n"));
            let len = clamped;
            // Every separator is a directory to make on the way: the path is
            // walked in place, each `/` written as a NUL and put back after its
            // prefix has been made.
            let counter = temps.slot("i64");
            ir.push_str(&format!("  store i64 1, ptr %{counter}\n"));
            let head = temps.next();
            let slot = temps.next();
            let more = temps.next();
            let body = temps.next();
            let step = temps.next();
            let done = temps.next();
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            ir.push_str(&format!("  %{slot} = load i64, ptr %{counter}\n"));
            ir.push_str(&format!("  %{more} = icmp ult i64 %{slot}, {len}\n"));
            ir.push_str(&format!("  br i1 %{more}, label %{body}, label %{done}\n"));
            ir.push_str(&format!("{body}:\n"));
            let at = temps.next();
            ir.push_str(&format!("  %{at} = getelementptr i8, ptr %{base}, i64 %{slot}\n"));
            let byte = temps.next();
            ir.push_str(&format!("  %{byte} = load i8, ptr %{at}\n"));
            let separator = temps.next();
            ir.push_str(&format!("  %{separator} = icmp eq i8 %{byte}, 47\n"));
            let split = temps.next();
            let keep = temps.next();
            ir.push_str(&format!("  br i1 %{separator}, label %{split}, label %{keep}\n"));
            ir.push_str(&format!("{split}:\n"));
            ir.push_str(&format!("  store i8 0, ptr %{at}\n"));
            ir.push_str(&format!("  call i32 @mkdir(ptr %{base}, i32 {DIR_MODE})\n"));
            ir.push_str(&format!("  store i8 47, ptr %{at}\n"));
            ir.push_str(&format!("  br label %{step}\n"));
            ir.push_str(&format!("{keep}:\n"));
            ir.push_str(&format!("  br label %{step}\n"));
            ir.push_str(&format!("{step}:\n"));
            let next = temps.next();
            ir.push_str(&format!("  %{next} = add i64 %{slot}, 1\n"));
            ir.push_str(&format!("  store i64 %{next}, ptr %{counter}\n"));
            ir.push_str(&format!("  br label %{head}\n"));
            ir.push_str(&format!("{done}:\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @mkdir(ptr %{base}, i32 {DIR_MODE})\n"));
            // An existing directory is what `create_dir_all` promises, not a
            // failure: `EEXIST` reads as success.
            let made = temps.next();
            ir.push_str(&format!("  %{made} = icmp eq i32 %{status}, 0\n"));
            let bufs = temps.next();
            ir.push_str(&format!("  %{bufs} = call ptr @__errno_location()\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{bufs}\n"));
            let exists = temps.next();
            ir.push_str(&format!("  %{exists} = icmp eq i32 %{code}, 17\n"));
            let fine = temps.next();
            ir.push_str(&format!("  %{fine} = or i1 %{made}, %{exists}\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{fine}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsRemoveFile => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let status = temps.next();
            ir.push_str(&format!("  %{status} = call i32 @unlink(ptr {path})\n"));
            let ok = temps.next();
            ir.push_str(&format!("  %{ok} = icmp eq i32 %{status}, 0\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{ok}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsWrite => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let (data, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let fd = temps.next();
            ir.push_str(&format!(
                "  %{fd} = call i32 @open(ptr {path}, i32 {O_CREAT_TRUNC}, i32 {CREATE_MODE})\n"
            ));
            let failed = temps.next();
            ir.push_str(&format!("  %{failed} = icmp slt i32 %{fd}, 0\n"));
            let wrote = temps.slot("i64");
            ir.push_str(&format!("  store i64 0, ptr %{wrote}\n"));
            // Whether the open itself failed, kept because an empty `contents` makes
            // "everything was written" true of a file that was never opened.
            let opened = temps.slot("i1");
            let holding = temps.next();
            ir.push_str(&format!("  %{holding} = xor i1 %{failed}, true\n"));
            ir.push_str(&format!("  store i1 %{holding}, ptr %{opened}\n"));
            let head = temps.next();
            let body = temps.next();
            let done = temps.next();
            let short = temps.next();
            ir.push_str(&format!("  br i1 %{failed}, label %{short}, label %{head}\n"));
            ir.push_str(&format!("{head}:\n"));
            let offset = temps.next();
            ir.push_str(&format!("  %{offset} = load i64, ptr %{wrote}\n"));
            let left = temps.next();
            ir.push_str(&format!("  %{left} = icmp ult i64 %{offset}, {len}\n"));
            ir.push_str(&format!("  br i1 %{left}, label %{body}, label %{done}\n"));
            ir.push_str(&format!("{body}:\n"));
            let here = temps.next();
            ir.push_str(&format!("  %{here} = getelementptr i8, ptr {data}, i64 %{offset}\n"));
            let rest = temps.next();
            ir.push_str(&format!("  %{rest} = sub i64 {len}, %{offset}\n"));
            let count = temps.next();
            ir.push_str(&format!("  %{count} = call i64 @write(i32 %{fd}, ptr %{here}, i64 %{rest})\n"));
            let stalled = temps.next();
            ir.push_str(&format!("  %{stalled} = icmp slt i64 %{count}, 1\n"));
            let advanced = temps.next();
            ir.push_str(&format!("  %{advanced} = add i64 %{offset}, %{count}\n"));
            ir.push_str(&format!("  store i64 %{advanced}, ptr %{wrote}\n"));
            ir.push_str(&format!("  br i1 %{stalled}, label %{short}, label %{head}\n"));
            ir.push_str(&format!("{done}:\n"));
            ir.push_str(&format!("  call i32 @close(i32 %{fd})\n"));
            ir.push_str(&format!("  br label %{short}\n"));
            let end = temps.next();
            ir.push_str(&format!("{short}:\n"));
            ir.push_str(&format!("  %{end} = load i64, ptr %{wrote}\n"));
            let complete = temps.next();
            ir.push_str(&format!("  %{complete} = icmp eq i64 %{end}, {len}\n"));
            let was_opened = temps.next();
            ir.push_str(&format!("  %{was_opened} = load i1, ptr %{opened}\n"));
            let whole = temps.next();
            ir.push_str(&format!("  %{whole} = and i1 %{complete}, %{was_opened}\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{whole}, i64 0, i64 -1\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FsReadDir => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let handle = temps.next();
            ir.push_str(&format!("  %{handle} = call ptr @opendir(ptr {path})\n"));
            let missing = temps.next();
            ir.push_str(&format!("  %{missing} = icmp eq ptr %{handle}, null\n"));
            let as_int = temps.next();
            ir.push_str(&format!("  %{as_int} = ptrtoint ptr %{handle} to i64\n"));
            let result = temps.next();
            ir.push_str(&format!("  %{result} = select i1 %{missing}, i64 -1, i64 %{as_int}\n"));
            store_raw(item, dest, dest_ty, &result, ir);
            Ok(())
        }
        Intrinsic::FileOpen | Intrinsic::FileCreate => {
            let (path, _) = c_path(item, args, 0, temps, ir)?;
            let flags = match intrinsic {
                Intrinsic::FileCreate => O_CREAT_TRUNC,
                _ => O_RDONLY,
            };
            let fd = temps.next();
            ir.push_str(&format!(
                "  %{fd} = call i32 @open(ptr {path}, i32 {flags}, i32 {CREATE_MODE})\n"
            ));
            let wide = temps.next();
            ir.push_str(&format!("  %{wide} = sext i32 %{fd} to i64\n"));
            store_raw(item, dest, dest_ty, &wide, ir);
            Ok(())
        }
        Intrinsic::FileRead | Intrinsic::FileWrite => {
            let fd = file_descriptor(item, args, temps, ir)?;
            let (data, len) = words(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let call = match intrinsic {
                Intrinsic::FileRead => "read",
                _ => "write",
            };
            let count = temps.next();
            ir.push_str(&format!("  %{count} = call i64 @{call}(i32 {fd}, ptr {data}, i64 {len})\n"));
            store_raw(item, dest, dest_ty, &count, ir);
            Ok(())
        }
        Intrinsic::FileSeek => {
            let fd = file_descriptor(item, args, temps, ir)?;
            let (offset, _) = value_of(item, &args.get(1).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let (whence, _) = value_of(item, &args.get(2).cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let moved = temps.next();
            ir.push_str(&format!("  %{moved} = call i64 @lseek(i32 {fd}, i64 {offset}, i32 {whence})\n"));
            store_raw(item, dest, dest_ty, &moved, ir);
            Ok(())
        }
        Intrinsic::MetadataLen | Intrinsic::MetadataIsFile | Intrinsic::MetadataIsDir => {
            let metadata = pointer_arg(item, args, 0, temps, ir)?;
            let (slot, _) = (0u32, 0u32);
            let _ = slot;
            let field = match intrinsic {
                Intrinsic::MetadataLen => 0,
                _ => 1,
            };
            let ty = operand_ty(item, &args[0]).ok_or("a metadata value with no type")?;
            let address = field_pointer(item, ty, field, &metadata, temps, ir)?;
            let result = temps.next();
            match intrinsic {
                Intrinsic::MetadataLen => {
                    ir.push_str(&format!("  %{result} = load i64, ptr {address}\n"));
                }
                _ => {
                    let mode = temps.next();
                    ir.push_str(&format!("  %{mode} = load i32, ptr {address}\n"));
                    let kind = temps.next();
                    ir.push_str(&format!("  %{kind} = and i32 %{mode}, 61440\n"));
                    let want = match intrinsic {
                        Intrinsic::MetadataIsFile => 32768,
                        _ => 16384,
                    };
                    ir.push_str(&format!("  %{result} = icmp eq i32 %{kind}, {want}\n"));
                }
            }
            // The destination's own width: a `u64` for the length and the `i1` a
            // `bool` is, which is what `store_raw` writes through.
            let written = match intrinsic {
                Intrinsic::MetadataLen => format!("i64 %{result}"),
                _ => format!("i1 %{result}"),
            };
            ir.push_str(&format!("  store {written}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::DirEntryFileName => {
            let entry = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("an entry with no type")?;
            let start = field_pointer(item, ty, 0, &entry, temps, ir)?;
            let length = temps.next();
            ir.push_str(&format!("  %{length} = call i64 @strlen(ptr {start})\n"));
            let with_ptr = temps.next();
            ir.push_str(&format!(
                "  %{with_ptr} = insertvalue {{ ptr, i64 }} undef, ptr {start}, 0\n"
            ));
            let text = temps.next();
            ir.push_str(&format!(
                "  %{text} = insertvalue {{ ptr, i64 }} %{with_ptr}, i64 %{length}, 1\n"
            ));
            ir.push_str(&format!("  store {{ ptr, i64 }} %{text}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::EnvVar => {
            // `getenv` returns a borrowed pointer into the environment, which is
            // static for the life of the process — the one borrowed `&str` this
            // surface hands out. A variable that is not set is an empty string
            // here: this build has no `Option` at a runtime call boundary, and a
            // build script asking for `OUT_DIR` under cargo always has one.
            let (name, _) = c_path(item, args, 0, temps, ir)?;
            let raw = temps.next();
            ir.push_str(&format!("  %{raw} = call ptr @getenv(ptr {name})\n"));
            let missing = temps.next();
            ir.push_str(&format!("  %{missing} = icmp eq ptr %{raw}, null\n"));
            let start = temps.next();
            ir.push_str(&format!("  %{start} = select i1 %{missing}, ptr {name}, ptr %{raw}\n"));
            let measured = temps.next();
            ir.push_str(&format!("  %{measured} = call i64 @strlen(ptr %{start})\n"));
            let length = temps.next();
            ir.push_str(&format!("  %{length} = select i1 %{missing}, i64 0, i64 %{measured}\n"));
            let with_ptr = temps.next();
            ir.push_str(&format!("  %{with_ptr} = insertvalue {{ ptr, i64 }} undef, ptr %{start}, 0\n"));
            let value = temps.next();
            ir.push_str(&format!("  %{value} = insertvalue {{ ptr, i64 }} %{with_ptr}, i64 %{length}, 1\n"));
            ir.push_str(&format!("  store {{ ptr, i64 }} %{value}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::ReadDirNext => {
            let handle = pointer_arg(item, args, 0, temps, ir)?;
            let entry = pointer_arg(item, args, 1, temps, ir)?;
            let naked = temps.next();
            ir.push_str(&format!("  %{naked} = load i64, ptr {handle}\n"));
            let dir = temps.next();
            ir.push_str(&format!("  %{dir} = inttoptr i64 %{naked} to ptr\n"));
            // `readdir` reports the end of a directory and an error the same way,
            // so `errno` is cleared first: a null with a zero `errno` is the end.
            let buffers = temps.next();
            ir.push_str(&format!("  %{buffers} = call ptr @__errno_location()\n"));
            ir.push_str(&format!("  store i32 0, ptr %{buffers}\n"));
            // `.` and `..` are not entries a directory has, by `read_dir`'s own
            // contract: rustc skips them, so this does too, before the name is
            // handed to the caller.
            let again = temps.next();
            ir.push_str(&format!("  br label %{again}\n"));
            ir.push_str(&format!("{again}:\n"));
            let found = temps.next();
            ir.push_str(&format!("  %{found} = call ptr @readdir(ptr %{dir})\n"));
            let empty = temps.next();
            ir.push_str(&format!("  %{empty} = icmp eq ptr %{found}, null\n"));
            let filled_bb = temps.next();
            let end_bb = temps.next();
            let join = temps.next();
            let dot_bb = temps.next();
            ir.push_str(&format!("  br i1 %{empty}, label %{end_bb}, label %{dot_bb}\n"));
            ir.push_str(&format!("{dot_bb}:\n"));
            let name_at = temps.next();
            ir.push_str(&format!("  %{name_at} = getelementptr i8, ptr %{found}, i64 19\n"));
            let first_byte = temps.next();
            ir.push_str(&format!("  %{first_byte} = load i8, ptr %{name_at}\n"));
            let is_dot = temps.next();
            ir.push_str(&format!("  %{is_dot} = icmp eq i8 %{first_byte}, 46\n"));
            let stop_bb = temps.next();
            ir.push_str(&format!("  br i1 %{is_dot}, label %{stop_bb}, label %{filled_bb}\n"));
            ir.push_str(&format!("{stop_bb}:\n"));
            let second_at = temps.next();
            ir.push_str(&format!("  %{second_at} = getelementptr i8, ptr %{name_at}, i64 1\n"));
            let second_byte = temps.next();
            ir.push_str(&format!("  %{second_byte} = load i8, ptr %{second_at}\n"));
            let is_dot_dot = temps.next();
            ir.push_str(&format!("  %{is_dot_dot} = icmp eq i8 %{second_byte}, 46\n"));
            let third_at = temps.next();
            let third_byte = temps.next();
            let ends = temps.next();
            let longer = temps.next();
            ir.push_str(&format!("  br i1 %{is_dot_dot}, label %{third_at}, label %{ends}\n"));
            ir.push_str(&format!("{third_at}:\n"));
            ir.push_str(&format!("  %{third_byte} = getelementptr i8, ptr %{name_at}, i64 2\n"));
            ir.push_str(&format!("  %{longer} = load i8, ptr %{third_byte}\n"));
            let tail = temps.next();
            ir.push_str(&format!("  %{tail} = icmp eq i8 %{longer}, 0\n"));
            ir.push_str(&format!("  br i1 %{tail}, label %{again}, label %{filled_bb}\n"));
            ir.push_str(&format!("{ends}:\n"));
            let lone = temps.next();
            ir.push_str(&format!("  %{lone} = icmp eq i8 %{second_byte}, 0\n"));
            ir.push_str(&format!("  br i1 %{lone}, label %{again}, label %{filled_bb}\n"));
            ir.push_str(&format!("{filled_bb}:\n"));
            // One entry: the name is `d_name` at offset 19 of `struct dirent`, and
            // it is copied into the entry's own buffer because `readdir` reuses its
            // own on the next call.
            let name = temps.next();
            ir.push_str(&format!("  %{name} = getelementptr i8, ptr %{found}, i64 19\n"));
            let ty = operand_ty(item, &args[1]).ok_or("an entry with no type")?;
            let start = field_pointer(item, ty, 0, &entry, temps, ir)?;
            let length = temps.next();
            ir.push_str(&format!("  %{length} = call i64 @strlen(ptr %{name})\n"));
            let copied = temps.next();
            ir.push_str(&format!("  %{copied} = add i64 %{length}, 1\n"));
            ir.push_str(&format!(
                "  call void @llvm.memcpy.p0.p0.i64(ptr {start}, ptr %{name}, i64 %{copied}, i1 false)\n"
            ));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{end_bb}:\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{buffers}\n"));
            let failed = temps.next();
            ir.push_str(&format!("  %{failed} = icmp ne i32 %{code}, 0\n"));
            let ended = temps.next();
            ir.push_str(&format!("  %{ended} = select i1 %{failed}, i32 -1, i32 0\n"));
            ir.push_str(&format!("  br label %{join}\n"));
            ir.push_str(&format!("{join}:\n"));
            let status = temps.next();
            ir.push_str(&format!("  %{status} = phi i32 [ 1, %{filled_bb} ], [ %{ended}, %{end_bb} ]\n"));
            ir.push_str(&format!("  store i32 %{status}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::OsErrorKind => {
            let buffers = temps.next();
            ir.push_str(&format!("  %{buffers} = call ptr @__errno_location()\n"));
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i32, ptr %{buffers}\n"));
            let kind = kind_of_errno(&code, temps, ir, "  ");
            let narrowed = temps.next();
            ir.push_str(&format!("  %{narrowed} = trunc i32 {kind} to i8\n"));
            ir.push_str(&format!("  store i8 %{narrowed}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::Utf8ValidUpTo => {
            let problem = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("a UTF-8 error with no type")?;
            let slot = field_pointer(item, ty, 0, &problem, temps, ir)?;
            let valid = temps.next();
            ir.push_str(&format!("  %{valid} = load i64, ptr {slot}\n"));
            store_raw(item, dest, dest_ty, &valid, ir);
            Ok(())
        }
        Intrinsic::ErrorKindOf => {
            // `Error` carries the kind's own code, and `ErrorKind`'s variants are
            // declared in that order, so the kind is the code as the enum's tag.
            let error = pointer_arg(item, args, 0, temps, ir)?;
            let ty = operand_ty(item, &args[0]).ok_or("an error value with no type")?;
            let slot = field_pointer(item, ty, 0, &error, temps, ir)?;
            let code = temps.next();
            ir.push_str(&format!("  %{code} = load i8, ptr {slot}\n"));
            let tag = temps.next();
            ir.push_str(&format!("  %{tag} = zext i8 %{code} to i32\n"));
            let enum_ty = item.llvm(dest_ty);
            let made = temps.next();
            ir.push_str(&format!("  %{made} = insertvalue {enum_ty} undef, i32 %{tag}, 0\n"));
            ir.push_str(&format!("  store {enum_ty} %{made}, ptr %l{}\n", dest.0));
            Ok(())
        }
        Intrinsic::StrFromUtf8 => {
            let (data, len) = words(item, &args.first().cloned().unwrap_or(Operand::Unit), temps, ir)?;
            let first = utf8_prefix(&data, &len, temps, ir)?;
            store_raw(item, dest, dest_ty, &first, ir);
            Ok(())
        }
    }
}

/// The errno a call may have left, as the kind code `io::Error` carries: one code
/// per kind the prelude declares, in the order it declares them.
fn kind_of_errno(code: &str, temps: &mut TempCounter, ir: &mut String, pad: &str) -> String {
    let mut current = "6".to_owned();
    for (errno, kind) in [(17, "2"), (13, "1"), (2, "0"), (21, "3"), (20, "4"), (22, "5")] {
        let hit = temps.next();
        ir.push_str(&format!("{pad}%{hit} = icmp eq i32 %{code}, {errno}\n"));
        let selected = temps.next();
        ir.push_str(&format!("{pad}%{selected} = select i1 %{hit}, i32 {kind}, i32 {current}\n"));
        current = format!("%{selected}");
    }
    current
}

/// A path argument, copied into a NUL-terminated buffer of its own: the kernel
/// wants a C string and a `&str` carries no terminator.
fn c_path(
    item: &CodegenItem<'_>,
    args: &[Operand],
    index: usize,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String), String> {
    let (data, len) = words(item, &args.get(index).cloned().unwrap_or(Operand::Unit), temps, ir)?;
    let buffer = temps.slot(&format!("[{} x i8]", PATH_BUF));
    let base = temps.next();
    ir.push_str(&format!("  %{base} = getelementptr inbounds [{} x i8], ptr %{buffer}, i64 0, i64 0\n", PATH_BUF));
    // A path longer than the buffer is cut to fit rather than copied past its end:
    // the copy length is clamped, so the kernel is handed a shorter path and
    // answers `ENOENT`, which the caller reads as an error like any other.
    let copy = temps.next();
    ir.push_str(&format!("  %{copy} = call i64 @llvm.umin.i64(i64 {len}, i64 {})", PATH_BUF - 1));
    ir.push_str(&format!("  call void @llvm.memcpy.p0.p0.i64(ptr %{base}, ptr {data}, i64 %{copy}, i1 false)\n"));
    let end = temps.next();
    ir.push_str(&format!("  %{end} = getelementptr i8, ptr %{base}, i64 %{copy}\n"));
    ir.push_str(&format!("  store i8 0, ptr %{end}\n"));
    // The clamped length is what a caller may copy or walk: the raw one belongs to
    // the caller's own argument, not to this buffer.
    let _ = len;
    Ok((format!("%{base}"), format!("%{copy}")))
}

/// A `&str` as `printf`'s `%.*s` takes it: a length and a pointer. Printing by
/// length rather than to the first NUL is what makes a string that is a window on
/// somebody else's buffer safe — `str::from_utf8` hands back a view of bytes whose
/// end is a length, not a terminator.
pub fn str_print_args(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (data, len) = words(item, operand, temps, ir)?;
    let width = match len.parse::<i64>() {
        Ok(value) => format!("{value}"),
        Err(_) => {
            let narrow = temps.next();
            ir.push_str(&format!("  %{narrow} = trunc i64 {len} to i32\n"));
            format!("%{narrow}")
        }
    };
    Ok(format!("i32 {width}, ptr {data}"))
}

/// Where a `&str`'s bytes start: what `printf`'s `%s` reads.
pub fn str_data(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (data, _) = words(item, operand, temps, ir)?;
    Ok(data)
}

/// The two words of a `&str` or a `&[u8]`: where its bytes start and how many
/// there are.
fn words(
    item: &CodegenItem<'_>,
    operand: &Operand,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<(String, String), String> {
    match operand {
        Operand::Str(index) => {
            let text = item.mir.literals.get(*index as usize).ok_or_else(|| format!("a string literal {index}, which is not in the table"))?;
            let data = temps.next();
            ir.push_str(&format!(
                "  %{data} = extractvalue {{ ptr, i64 }} {{ ptr @.str.{index}, i64 {} }}, 0\n",
                text.len()
            ));
            Ok((format!("%{data}"), text.len().to_string()))
        }
        Operand::Copy(local) => {
            let pointer = temps.next();
            ir.push_str(&format!(
                "  %{pointer} = getelementptr {{ ptr, i64 }}, ptr %l{}, i32 0, i32 0\n",
                local.0
            ));
            let data = temps.next();
            ir.push_str(&format!("  %{data} = load ptr, ptr %{pointer}\n"));
            let len_at = temps.next();
            ir.push_str(&format!(
                "  %{len_at} = getelementptr {{ ptr, i64 }}, ptr %l{}, i32 0, i32 1\n",
                local.0
            ));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = load i64, ptr %{len_at}\n"));
            Ok((format!("%{data}"), format!("%{len}")))
        }
        other => {
            let (value, _) = value_of(item, other, temps, ir)?;
            let slot = temps.slot("{ ptr, i64 }");
            ir.push_str(&format!("  store {{ ptr, i64 }} {value}, ptr %{slot}\n"));
            let pointer = temps.next();
            ir.push_str(&format!("  %{pointer} = getelementptr {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 0\n"));
            let data = temps.next();
            ir.push_str(&format!("  %{data} = load ptr, ptr %{pointer}\n"));
            let len_at = temps.next();
            ir.push_str(&format!("  %{len_at} = getelementptr {{ ptr, i64 }}, ptr %{slot}, i32 0, i32 1\n"));
            let len = temps.next();
            ir.push_str(&format!("  %{len} = load i64, ptr %{len_at}\n"));
            Ok((format!("%{data}"), format!("%{len}")))
        }
    }
}

/// A `&T` argument, as the pointer it is.
fn pointer_arg(
    item: &CodegenItem<'_>,
    args: &[Operand],
    index: usize,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let (value, _) = value_of(item, &args.get(index).cloned().unwrap_or(Operand::Unit), temps, ir)?;
    Ok(value)
}

/// The address of one field of the ADT a reference points at.
fn field_pointer(
    item: &CodegenItem<'_>,
    reference: Ty,
    field: u32,
    pointer: &str,
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let Ty::Ref { def, .. } = reference else {
        return Err(format!("a field of a `{}`, which is not a reference", reference.name()));
    };
    let pointee = Ty::Adt(def);
    let struct_ty = item.llvm(pointee);
    if struct_ty == "void" {
        return Err("a field of a zero-sized value".to_owned());
    }
    let slot = item.layout(def).and_then(|layout| layout.llvm_index(0, field)).unwrap_or(field);
    let address = temps.next();
    ir.push_str(&format!(
        "  %{address} = getelementptr inbounds {struct_ty}, ptr {pointer}, i32 0, i32 {slot}\n"
    ));
    Ok(format!("%{address}"))
}

/// The file descriptor a `&File` (or a `&ReadDir`) holds: its first field.
fn file_descriptor(
    item: &CodegenItem<'_>,
    args: &[Operand],
    temps: &mut TempCounter,
    ir: &mut String,
) -> Result<String, String> {
    let pointer = pointer_arg(item, args, 0, temps, ir)?;
    let ty = operand_ty(item, &args[0]).ok_or("a file handle with no type")?;
    let address = field_pointer(item, ty, 0, &pointer, temps, ir)?;
    let fd = temps.next();
    ir.push_str(&format!("  %{fd} = load i32, ptr {address}\n"));
    Ok(format!("%{fd}"))
}

/// The UTF-8 check: `0` for a well-formed byte string, and otherwise one past the
/// offset of the first byte that is not — which is the `valid_up_to` an
/// `Utf8Error` carries.
///
/// The walk is structural: a lead byte decides how many continuation bytes follow
/// it, and a lone continuation byte or a wrong count fails. Overlong forms and
/// surrogates pass, which `compiler/corpus/README.md` names beside the surface.
fn utf8_prefix(data: &str, len: &str, temps: &mut TempCounter, ir: &mut String) -> Result<String, String> {
    let index = temps.slot("i64");
    let position = temps.slot("i64");
    // Where the sequence being read started: `valid_up_to` is the offset of the
    // first byte of the invalid sequence, not the byte the walk stopped on.
    let sequence = temps.slot("i64");
    let owed = temps.slot("i32");
    ir.push_str(&format!("  store i64 0, ptr %{index}\n"));
    let head = temps.next();
    let body = temps.next();
    let walk = temps.next();
    let cont = temps.next();
    let advance = temps.next();
    let reject = temps.next();
    let ok_bb = temps.next();
    let end = temps.next();
    ir.push_str(&format!("  br label %{head}\n"));

    ir.push_str(&format!("{head}:\n"));
    let at = temps.next();
    ir.push_str(&format!("  %{at} = load i64, ptr %{index}\n"));
    let more = temps.next();
    ir.push_str(&format!("  %{more} = icmp ult i64 %{at}, {len}\n"));
    ir.push_str(&format!("  br i1 %{more}, label %{body}, label %{ok_bb}\n"));

    ir.push_str(&format!("{body}:\n"));
    ir.push_str(&format!("  store i64 %{at}, ptr %{position}\n"));
    ir.push_str(&format!("  store i64 %{at}, ptr %{sequence}\n"));
    let here = temps.next();
    ir.push_str(&format!("  %{here} = getelementptr i8, ptr {data}, i64 %{at}\n"));
    let byte = temps.next();
    ir.push_str(&format!("  %{byte} = load i8, ptr %{here}\n"));
    let wide = temps.next();
    ir.push_str(&format!("  %{wide} = zext i8 %{byte} to i32\n"));
    let ascii = temps.next();
    ir.push_str(&format!("  %{ascii} = icmp ult i32 %{wide}, 128\n"));
    let two = temps.next();
    ir.push_str(&format!("  %{two} = and i32 %{wide}, 224\n"));
    let is_two = temps.next();
    ir.push_str(&format!("  %{is_two} = icmp eq i32 %{two}, 192\n"));
    let three = temps.next();
    ir.push_str(&format!("  %{three} = and i32 %{wide}, 240\n"));
    let is_three = temps.next();
    ir.push_str(&format!("  %{is_three} = icmp eq i32 %{three}, 224\n"));
    let four = temps.next();
    ir.push_str(&format!("  %{four} = and i32 %{wide}, 248\n"));
    let is_four = temps.next();
    ir.push_str(&format!("  %{is_four} = icmp eq i32 %{four}, 240\n"));
    let wanted2 = temps.next();
    ir.push_str(&format!("  %{wanted2} = select i1 %{is_two}, i32 1, i32 -1\n"));
    let wanted3 = temps.next();
    ir.push_str(&format!("  %{wanted3} = select i1 %{is_three}, i32 2, i32 %{wanted2}\n"));
    let wanted4 = temps.next();
    ir.push_str(&format!("  %{wanted4} = select i1 %{is_four}, i32 3, i32 %{wanted3}\n"));
    let wanted = temps.next();
    ir.push_str(&format!("  %{wanted} = select i1 %{ascii}, i32 0, i32 %{wanted4}\n"));
    ir.push_str(&format!("  store i32 %{wanted}, ptr %{owed}\n"));
    let bad_lead = temps.next();
    ir.push_str(&format!("  %{bad_lead} = icmp slt i32 %{wanted}, 0\n"));
    ir.push_str(&format!("  br i1 %{bad_lead}, label %{reject}, label %{walk}\n"));

    ir.push_str(&format!("{walk}:\n"));
    let left = temps.next();
    ir.push_str(&format!("  %{left} = load i32, ptr %{owed}\n"));
    let owing = temps.next();
    ir.push_str(&format!("  %{owing} = icmp sgt i32 %{left}, 0\n"));
    ir.push_str(&format!("  br i1 %{owing}, label %{cont}, label %{advance}\n"));

    ir.push_str(&format!("{cont}:\n"));
    let cursor = temps.next();
    ir.push_str(&format!("  %{cursor} = load i64, ptr %{position}\n"));
    let following = temps.next();
    ir.push_str(&format!("  %{following} = add i64 %{cursor}, 1\n"));
    ir.push_str(&format!("  store i64 %{following}, ptr %{position}\n"));
    let past = temps.next();
    ir.push_str(&format!("  %{past} = icmp uge i64 %{following}, {len}\n"));
    let check = temps.next();
    ir.push_str(&format!("  br i1 %{past}, label %{reject}, label %{check}\n"));
    ir.push_str(&format!("{check}:\n"));
    let address = temps.next();
    ir.push_str(&format!("  %{address} = getelementptr i8, ptr {data}, i64 %{following}\n"));
    let next_byte = temps.next();
    ir.push_str(&format!("  %{next_byte} = load i8, ptr %{address}\n"));
    let next_wide = temps.next();
    ir.push_str(&format!("  %{next_wide} = zext i8 %{next_byte} to i32\n"));
    let top = temps.next();
    ir.push_str(&format!("  %{top} = and i32 %{next_wide}, 192\n"));
    let continuation = temps.next();
    ir.push_str(&format!("  %{continuation} = icmp eq i32 %{top}, 128\n"));
    let fewer = temps.next();
    ir.push_str(&format!("  %{fewer} = sub i32 %{left}, 1\n"));
    ir.push_str(&format!("  store i32 %{fewer}, ptr %{owed}\n"));
    ir.push_str(&format!("  br i1 %{continuation}, label %{walk}, label %{reject}\n"));

    ir.push_str(&format!("{advance}:\n"));
    let cursor = temps.next();
    ir.push_str(&format!("  %{cursor} = load i64, ptr %{position}\n"));
    let stepped = temps.next();
    ir.push_str(&format!("  %{stepped} = add i64 %{cursor}, 1\n"));
    ir.push_str(&format!("  store i64 %{stepped}, ptr %{index}\n"));
    ir.push_str(&format!("  br label %{head}\n"));

    ir.push_str(&format!("{reject}:\n"));
    let failed_at = temps.next();
    ir.push_str(&format!("  %{failed_at} = load i64, ptr %{sequence}\n"));
    let bad = temps.next();
    ir.push_str(&format!("  %{bad} = add i64 %{failed_at}, 1\n"));
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{ok_bb}:\n"));
    ir.push_str(&format!("  br label %{end}\n"));

    ir.push_str(&format!("{end}:\n"));
    let answer = temps.next();
    ir.push_str(&format!("  %{answer} = phi i64 [ %{bad}, %{reject} ], [ 0, %{ok_bb} ]\n"));
    Ok(format!("%{answer}"))
}

/// The raw value into the destination local, at the width the MIR asked for.
fn store_raw(item: &CodegenItem<'_>, dest: Local, dest_ty: Ty, value: &str, ir: &mut String) {
    if item.llvm(dest_ty) == "void" {
        return;
    }
    // A temporary's name is written without its sigil where it is minted, and with
    // one where it is read; this is the one place that decides which.
    let named = match value.chars().next() {
        Some('%') | Some('@') | Some('-') | Some('0'..='9') => value.to_owned(),
        _ => format!("%{value}"),
    };
    ir.push_str(&format!("  store {} {named}, ptr %l{}\n", item.llvm(dest_ty), dest.0));
}

