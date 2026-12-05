//! The LLVM half: `experiments/codegen-feed`'s feed, driven from inside this
//! process.
//!
//! The functions here are codegen-feed's `add_item`, `add_function`,
//! `hash_function`, `Llvm`, `Opt` and `ContextMode` carried across unchanged, so
//! the composed pipeline builds the same modules, names the same functions and
//! optimises with the same pass pipeline. The equivalence gate is what keeps the
//! copy honest: `pipeline join --object-hashes` and
//! `codegen-feed feed --object-hashes` over the same bundle must write the same
//! per-item `sha256` list, and their `function_hash` and `row_fold` must agree.
//! If this file drifts from codegen-feed, that comparison fails.

use std::ffi::{CStr, CString};
use std::os::unix::ffi::OsStrExt;

use bundle::format::ItemBlock;
use llvm_sys::core::*;
use llvm_sys::error::{LLVMDisposeErrorMessage, LLVMGetErrorMessage};
use llvm_sys::prelude::*;
use llvm_sys::target::*;
use llvm_sys::target_machine::*;
use llvm_sys::transforms::pass_builder::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Opt {
    O0,
    O2,
}

impl Opt {
    fn pipeline(self) -> CString {
        match self {
            Opt::O0 => CString::new("default<O0>").unwrap(),
            Opt::O2 => CString::new("default<O2>").unwrap(),
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Opt::O0 => "O0",
            Opt::O2 => "O2",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ContextMode {
    Reuse,
    Fresh,
}

impl ContextMode {
    pub fn name(self) -> &'static str {
        match self {
            ContextMode::Reuse => "reuse",
            ContextMode::Fresh => "fresh",
        }
    }
}

pub fn llvm_version() -> String {
    let (mut major, mut minor, mut patch) = (0u32, 0u32, 0u32);
    unsafe { LLVMGetVersion(&mut major, &mut minor, &mut patch) };
    format!("{major}.{minor}.{patch}")
}

/// A target machine and the pass pipeline, built once per process.
pub struct Llvm {
    pub tm: LLVMTargetMachineRef,
    triple: CString,
    data_layout: CString,
    pipeline: CString,
}

impl Llvm {
    pub unsafe fn new(opt: Opt) -> Result<Self, String> {
        if LLVM_InitializeNativeTarget() != 0 {
            return Err("LLVM_InitializeNativeTarget failed".into());
        }
        if LLVM_InitializeNativeAsmPrinter() != 0 {
            return Err("LLVM_InitializeNativeAsmPrinter failed".into());
        }
        let triple = LLVMGetDefaultTargetTriple();
        if triple.is_null() {
            return Err("LLVMGetDefaultTargetTriple returned null".into());
        }
        let triple = CStr::from_ptr(triple).to_owned();
        let mut target = std::ptr::null_mut();
        let mut err = std::ptr::null_mut();
        if LLVMGetTargetFromTriple(triple.as_ptr(), &mut target, &mut err) != 0 {
            let msg = if err.is_null() {
                "LLVMGetTargetFromTriple failed".to_string()
            } else {
                let s = CStr::from_ptr(err).to_string_lossy().into_owned();
                LLVMDisposeMessage(err);
                s
            };
            return Err(msg);
        }
        let cpu = LLVMGetHostCPUName();
        let features = LLVMGetHostCPUFeatures();
        let level = match opt {
            Opt::O0 => LLVMCodeGenOptLevel::LLVMCodeGenLevelNone,
            Opt::O2 => LLVMCodeGenOptLevel::LLVMCodeGenLevelDefault,
        };
        let tm = LLVMCreateTargetMachine(
            target,
            triple.as_ptr(),
            cpu,
            features,
            level,
            LLVMRelocMode::LLVMRelocPIC,
            LLVMCodeModel::LLVMCodeModelDefault,
        );
        LLVMDisposeMessage(cpu);
        LLVMDisposeMessage(features);
        if tm.is_null() {
            return Err("LLVMCreateTargetMachine returned null".into());
        }
        let td = LLVMCreateTargetDataLayout(tm);
        let dl = LLVMCopyStringRepOfTargetData(td);
        let data_layout = CStr::from_ptr(dl).to_owned();
        LLVMDisposeMessage(dl);
        LLVMDisposeTargetData(td);
        Ok(Self {
            tm,
            triple,
            data_layout,
            pipeline: opt.pipeline(),
        })
    }

    pub unsafe fn new_module(&self, ctx: LLVMContextRef, name: &CStr) -> LLVMModuleRef {
        let module = LLVMModuleCreateWithNameInContext(name.as_ptr(), ctx);
        LLVMSetTarget(module, self.triple.as_ptr());
        LLVMSetDataLayout(module, self.data_layout.as_ptr());
        module
    }

    pub unsafe fn run_passes(
        &self,
        module: LLVMModuleRef,
        opts: LLVMPassBuilderOptionsRef,
    ) -> Result<(), String> {
        let err = LLVMRunPasses(module, self.pipeline.as_ptr(), self.tm, opts);
        if err.is_null() {
            Ok(())
        } else {
            let msg = LLVMGetErrorMessage(err);
            let text = CStr::from_ptr(msg).to_string_lossy().into_owned();
            LLVMDisposeErrorMessage(msg);
            Err(text)
        }
    }

    pub unsafe fn emit(&self, module: LLVMModuleRef, path: &CStr) -> Result<u64, String> {
        let mut err = std::ptr::null_mut();
        let rc = LLVMTargetMachineEmitToFile(
            self.tm,
            module,
            path.as_ptr() as *const _,
            LLVMCodeGenFileType::LLVMObjectFile,
            &mut err,
        );
        if rc != 0 {
            let msg = if err.is_null() {
                "LLVMTargetMachineEmitToFile failed".to_string()
            } else {
                let s = CStr::from_ptr(err).to_string_lossy().into_owned();
                LLVMDisposeMessage(err);
                s
            };
            return Err(msg);
        }
        let p = std::path::Path::new(std::ffi::OsStr::from_bytes(path.to_bytes()));
        Ok(std::fs::metadata(p).map(|m| m.len()).unwrap_or(0))
    }

    pub unsafe fn dispose(self) {
        LLVMDisposeTargetMachine(self.tm);
    }
}

#[derive(Default)]
pub struct Counts {
    pub items: u64,
    pub bodies: u64,
    pub stmts: u64,
    pub functions: u64,
    /// A sum of per-function IR hashes: order-independent, so two arms that
    /// built the same functions agree even with different module boundaries.
    pub function_hash: u64,
    /// A fold over the item rows both arms consumed.
    pub row_fold: u64,
}

pub fn fold(hash: u64, word: u64) -> u64 {
    let mut h = hash ^ word;
    h = h.wrapping_mul(0x100_0000_01b3);
    h.rotate_left(5) ^ 0x9e37_79b9_7f4a_7c15
}

unsafe fn hash_function(f: LLVMValueRef) -> u64 {
    let text = LLVMPrintValueToString(f);
    if text.is_null() {
        return 0;
    }
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for &b in CStr::from_ptr(text).to_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    LLVMDisposeMessage(text);
    hash
}

/// One item's bodies become functions in `module`. Names are a function of the
/// item and body index only, so the feed's per-item modules and the batch's one
/// module build byte-identical function IR.
pub unsafe fn add_item(
    ctx: LLVMContextRef,
    module: LLVMModuleRef,
    builder: LLVMBuilderRef,
    item: u64,
    block: &ItemBlock,
    counts: &mut Counts,
) {
    let i64t = LLVMInt64TypeInContext(ctx);
    let mut params = [i64t, i64t];
    let fnty = LLVMFunctionType(i64t, params.as_mut_ptr(), 2, 0);

    if block.bodies.is_empty() {
        let name = CString::new(format!("i{item}")).unwrap();
        let f = add_function(
            builder,
            module,
            i64t,
            fnty,
            &name,
            item,
            0,
            &block.stmt_rows,
        );
        counts.functions += 1;
        counts.function_hash = counts.function_hash.wrapping_add(hash_function(f));
    } else {
        for (j, body) in block.bodies.iter().enumerate() {
            let lo = body.stmt_start as usize;
            let hi = lo + body.stmt_len as usize;
            let stmts = block.stmt_rows.get(lo..hi).unwrap_or(&[]);
            let name = CString::new(format!("i{item}_b{j}")).unwrap();
            let f = add_function(builder, module, i64t, fnty, &name, item, j as u64, stmts);
            counts.functions += 1;
            counts.function_hash = counts.function_hash.wrapping_add(hash_function(f));
        }
    }
}

unsafe fn add_function(
    builder: LLVMBuilderRef,
    module: LLVMModuleRef,
    i64t: LLVMTypeRef,
    fnty: LLVMTypeRef,
    name: &CStr,
    item: u64,
    body: u64,
    stmts: &[bundle::ir::StmtRow],
) -> LLVMValueRef {
    let f = LLVMAddFunction(module, name.as_ptr(), fnty);
    let bb =
        LLVMAppendBasicBlockInContext(LLVMGetTypeContext(i64t), f, b"entry\0".as_ptr() as *const _);
    LLVMPositionBuilderAtEnd(builder, bb);
    let a0 = LLVMGetParam(f, 0);
    let a1 = LLVMGetParam(f, 1);
    let mut acc = LLVMBuildAdd(builder, a0, a1, b"seed\0".as_ptr() as *const _);
    let anchor = LLVMConstInt(i64t, (item ^ (body << 32)) as u64, 0);
    for row in stmts {
        let c1 = LLVMConstInt(
            i64t,
            row.hash ^ (row.kind as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
            0,
        );
        let c2 = LLVMConstInt(
            i64t,
            (row.span.lo as u64) ^ ((row.span.width as u64) << 20),
            0,
        );
        let m = LLVMBuildMul(builder, acc, c1, b"m\0".as_ptr() as *const _);
        let x = LLVMBuildXor(builder, m, c2, b"x\0".as_ptr() as *const _);
        acc = LLVMBuildAdd(builder, x, anchor, b"s\0".as_ptr() as *const _);
    }
    LLVMBuildRet(builder, acc);
    f
}
