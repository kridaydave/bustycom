use std::alloc::{GlobalAlloc, Layout, System};
use std::mem::size_of;
use std::sync::atomic::{AtomicU64, Ordering};

struct Count;
static LIVE: AtomicU64 = AtomicU64::new(0);
static PEAK: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Count {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = System.alloc(l);
        if !p.is_null() {
            let n = LIVE.fetch_add(l.size() as u64, Ordering::Relaxed) + l.size() as u64;
            PEAK.fetch_max(n, Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        System.dealloc(p, l);
        LIVE.fetch_sub(l.size() as u64, Ordering::Relaxed);
    }
}

#[global_allocator]
static A: Count = Count;

fn hwm_kb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    for line in s.lines() {
        if let Some(r) = line.strip_prefix("VmHWM:") {
            return r.trim().trim_end_matches(" kB").trim().parse().unwrap_or(0);
        }
    }
    0
}

fn sizes() {
    for (n, s) in [
        ("syn::File", size_of::<syn::File>()),
        ("syn::Item", size_of::<syn::Item>()),
        ("syn::Expr", size_of::<syn::Expr>()),
        ("syn::Stmt", size_of::<syn::Stmt>()),
        ("syn::Type", size_of::<syn::Type>()),
        ("syn::Pat", size_of::<syn::Pat>()),
        ("syn::Attribute", size_of::<syn::Attribute>()),
        ("syn::ItemFn", size_of::<syn::ItemFn>()),
        ("syn::Signature", size_of::<syn::Signature>()),
        ("syn::Block", size_of::<syn::Block>()),
        ("proc_macro2::TokenStream", size_of::<proc_macro2::TokenStream>()),
        ("proc_macro2::TokenTree", size_of::<proc_macro2::TokenTree>()),
        ("syn::Lit", size_of::<syn::Lit>()),
        ("syn::Path", size_of::<syn::Path>()),
    ] {
        println!("{{\"kind\":\"size\",\"type\":\"{n}\",\"bytes\":{s}}}");
    }
}

fn files(root: &str) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![std::path::PathBuf::from(root)];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().map(|x| x == "rs").unwrap_or(false) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("sizes") => sizes(),
        Some("parse") => {
            let root = &args[1];
            let hold = args.iter().any(|a| a == "--hold");
            let fs = files(root);
            let mut src_bytes = 0u64;
            let mut items = 0u64;
            let mut files_ok = 0u64;
            let mut held: Vec<syn::File> = Vec::new();
            let base_live = LIVE.load(Ordering::Relaxed);
            PEAK.store(base_live, Ordering::Relaxed);
            let mut max_file_live = 0u64;
            let mut max_file_growth = 0u64;
            let mut worst: Vec<(u64, u64, String)> = Vec::new();
            for f in &fs {
                let text = std::fs::read_to_string(f).unwrap();
                src_bytes += text.len() as u64;
                // The high-water mark before this file: what the file adds above
                // the run's previous maximum is the file's own incremental cost,
                // which is a lower bound (a file smaller than the tallest so far
                // adds nothing measurable).
                let before = PEAK.load(Ordering::Relaxed);
                match syn::parse_file(&text) {
                    Ok(ast) => {
                        files_ok += 1;
                        items += ast.items.len() as u64;
                        let ast_bytes = LIVE.load(Ordering::Relaxed).saturating_sub(base_live);
                        worst.push((ast_bytes, text.len() as u64, f.display().to_string()));
                        if hold {
                            held.push(ast);
                        } else {
                            drop(ast);
                        }
                    }
                    Err(e) => eprintln!("parse error {}: {e}", f.display()),
                }
                let live = LIVE.load(Ordering::Relaxed);
                if live > max_file_live { max_file_live = live; }
                let growth = PEAK.load(Ordering::Relaxed).saturating_sub(before);
                if growth > max_file_growth { max_file_growth = growth; }
            }
            worst.sort_by(|a, b| b.0.cmp(&a.0));
            for (ab, sb, path) in worst.iter().take(3) {
                println!("{{\"kind\":\"worst\",\"ast_bytes\":{ab},\"source_bytes\":{sb},\"path\":\"{path}\"}}");
            }
            println!(
                "{{\"kind\":\"parse\",\"root\":\"{root}\",\"mode\":\"{}\",\"files\":{},\"files_ok\":{},\"items\":{},\"source_bytes\":{},\"peak_live_bytes\":{},\"max_file_live_bytes\":{},\"max_file_growth_bytes\":{},\"held\":{},\"vmhwm_kb\":{}}}",
                if hold { "hold" } else { "stream" },
                fs.len(), files_ok, items, src_bytes,
                PEAK.load(Ordering::Relaxed).saturating_sub(base_live),
                max_file_live.saturating_sub(base_live),
                max_file_growth,
                held.len(), hwm_kb()
            );
            std::hint::black_box(&held);
        }
        _ => {
            eprintln!("usage: synprobe sizes | synprobe parse <root> [--hold]");
            std::process::exit(2);
        }
    }
}
