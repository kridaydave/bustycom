//! The process transport: one long-lived `busty-macro-host` child, one request per
//! line.
//!
//! The choice this file embodies is priced in `docs/proc-macro-hosting.md`. A host
//! process costs its own floor in memory that the compiler's budget does not see,
//! and buys isolation: a macro that aborts the process, or a dylib the loader
//! cannot open, ends the *child*, and the compiler reports a coded refusal naming
//! the macro and crate. In-process loading is cheaper and can kill the compiler,
//! so it is available for measurement and never the default.
//!
//! The pipe is not private to this protocol. A macro under expansion shares the
//! child's stdout and may print; on stderr it may print a great deal, and a pipe
//! nobody drains fills and hangs the macro mid-write. So every request carries a
//! `seq` the host echoes on its answer, and the client skips lines that are not
//! that answer (bounded, so a macro that never stops printing is still a refusal
//! rather than a hang); the child's stderr goes to `/dev/null`, because a panic
//! reaches the compiler through the protocol, not through the macro's stderr.
//!
//! There is no per-expansion timeout, matching rustc: a macro that loops forever
//! hangs the compiler that invoked it.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use crate::{json, ErrorCode, MacroError, MacroKind};

/// One request line.
#[derive(Clone, Debug)]
pub struct Request {
    pub op: Op,
    pub dylib: PathBuf,
    pub kind: Option<MacroKind>,
    pub name: Option<String>,
    pub input: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Op {
    /// Load the crate and answer its declarations.
    List,
    /// Expand one derive over `input`.
    Derive,
}

impl Request {
    pub fn list(dylib: impl Into<PathBuf>) -> Request {
        Request { op: Op::List, dylib: dylib.into(), kind: None, name: None, input: None }
    }

    pub fn derive(dylib: impl Into<PathBuf>, name: impl Into<String>, input: impl Into<String>) -> Request {
        Request {
            op: Op::Derive,
            dylib: dylib.into(),
            kind: Some(MacroKind::Derive),
            name: Some(name.into()),
            input: Some(input.into()),
        }
    }

    /// The request as one line, tagged with the id the answer must echo.
    pub fn to_json(&self, seq: u64) -> String {
        let mut out = format!("{{\"seq\":{seq},\"op\":");
        out.push_str(&json::quote(match self.op {
            Op::List => "list",
            Op::Derive => "derive",
        }));
        out.push_str(",\"dylib\":");
        out.push_str(&json::quote(&self.dylib.display().to_string()));
        if let Some(kind) = self.kind {
            out.push_str(",\"kind\":");
            out.push_str(&json::quote(kind.as_str()));
        }
        if let Some(name) = &self.name {
            out.push_str(",\"name\":");
            out.push_str(&json::quote(name));
        }
        if let Some(input) = &self.input {
            out.push_str(",\"input\":");
            out.push_str(&json::quote(input));
        }
        out.push('}');
        out
    }
}

/// One response line, decoded.
#[derive(Clone, Debug)]
pub struct Response {
    pub ok: bool,
    /// The crate the answer is about, resolved by the host from the dylib itself.
    pub crate_name: Option<String>,
    pub tokens: Option<String>,
    pub macros: Vec<(String, MacroKind)>,
    /// The host's own peak resident set, in kB, when it answered. A measurement of
    /// the host process, not of the compiler.
    pub peak_vm_hwm_kb: Option<u64>,
    pub vm_rss_kb: Option<u64>,
    pub load_vm_hwm_kb: Option<u64>,
    pub error: Option<MacroError>,
}

/// How many lines the client reads past before calling the host lost in its own
/// output. A macro that prints thousands of lines is tolerated; one that prints
/// without end is a refusal naming the host, not a compiler that hangs.
const MAX_SKIPPED_LINES: usize = 4096;

impl Response {
    /// The answer to request `seq`, or `None` when the line is not one: a macro's
    /// own `println!` is on the same pipe, and it is not a protocol message.
    pub fn parse_for(line: &str, seq: u64) -> Option<Response> {
        let fields = json::parse_object(line)?;
        match json::field(&fields, "seq").and_then(|value| value.parse::<u64>().ok()) {
            Some(found) if found == seq => Response::parse(line),
            _ => None,
        }
    }

    pub fn parse(line: &str) -> Option<Response> {
        let fields = json::parse_object(line)?;
        let ok = json::field(&fields, "ok") == Some("true");
        let number = |key: &str| json::field(&fields, key).and_then(|v| v.parse().ok());
        let mut macros = Vec::new();
        if let Some(list) = json::field(&fields, "macros") {
            for entry in list.split(';').filter(|e| !e.is_empty()) {
                if let Some((kind, name)) = entry.split_once(':') {
                    if let Some(kind) = MacroKind::parse(kind) {
                        macros.push((name.to_owned(), kind));
                    }
                }
            }
        }
        let error = if ok {
            None
        } else {
            let code = json::field(&fields, "code").and_then(ErrorCode::parse).unwrap_or(ErrorCode::HostExited);
            Some(MacroError {
                code,
                message: json::field(&fields, "message").unwrap_or("the host refused without a reason").to_owned(),
                krate: json::field(&fields, "crate").map(str::to_owned),
                macro_name: json::field(&fields, "macro").map(str::to_owned),
            })
        };
        Some(Response {
            ok,
            crate_name: json::field(&fields, "crate").map(str::to_owned),
            tokens: json::field(&fields, "tokens").map(str::to_owned),
            macros,
            peak_vm_hwm_kb: number("peak_vm_hwm_kb"),
            vm_rss_kb: number("vm_rss_kb"),
            load_vm_hwm_kb: number("load_vm_hwm_kb"),
            error,
        })
    }
}

/// A running host process and its pipe.
pub struct HostProcess {
    path: PathBuf,
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    /// The id the next request carries; answers echo it.
    seq: u64,
}

impl HostProcess {
    /// Start `binary` and wait for its first read. The host is asked nothing until
    /// the first request, so this is the compiler telling the operating system it
    /// is about to need a second process, not the expansion itself.
    pub fn spawn(binary: &Path) -> Result<HostProcess, MacroError> {
        let mut child = Command::new(binary)
            .arg("serve")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // Drained by nobody, a piped stderr fills and the macro blocks on its
            // next `eprintln!`; a macro's panic is carried by the protocol instead.
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| {
                MacroError::new(
                    ErrorCode::HostExited,
                    format!("could not start the proc-macro host `{}`: {e}", binary.display()),
                )
            })?;
        let stdin = child.stdin.take().expect("a piped stdin");
        let stdout = BufReader::new(child.stdout.take().expect("a piped stdout"));
        Ok(HostProcess { path: binary.to_owned(), child, stdin, stdout, seq: 0 })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn request(&mut self, request: &Request) -> Result<Response, MacroError> {
        self.seq += 1;
        let seq = self.seq;
        let line = request.to_json(seq);
        if let Err(e) = writeln!(self.stdin, "{line}").and_then(|_| self.stdin.flush()) {
            return Err(self.died(format!("could not write to the host: {e}")));
        }
        let mut skipped = 0usize;
        let mut answer = String::new();
        loop {
            answer.clear();
            match self.stdout.read_line(&mut answer) {
                Ok(0) => return Err(self.died("the host exited without answering".to_owned())),
                Ok(_) => {
                    if let Some(response) = Response::parse_for(answer.trim_end(), seq) {
                        return Ok(response);
                    }
                    skipped += 1;
                    if skipped > MAX_SKIPPED_LINES {
                        return Err(MacroError::new(
                            ErrorCode::HostExited,
                            format!(
                                "the proc-macro host `{}` printed more than {MAX_SKIPPED_LINES} lines without answering request {seq}: \
                                 a macro on the pipe wrote over the protocol",
                                self.path.display()
                            ),
                        ));
                    }
                }
                Err(e) => return Err(self.died(format!("could not read from the host: {e}"))),
            }
        }
    }

    /// Expand one derive on the child and return its token text.
    pub fn expand_derive(
        &mut self,
        dylib: &Path,
        name: &str,
        input: &str,
    ) -> Result<String, MacroError> {
        let response = self.request(&Request::derive(dylib, name, input))?;
        match (response.ok, response.tokens) {
            (true, Some(tokens)) => Ok(tokens),
            (true, None) => Err(MacroError::new(ErrorCode::HostExited, "the host answered success with no tokens")),
            (false, _) => Err(response.error.unwrap_or_else(|| {
                MacroError::new(ErrorCode::HostExited, "the host answered failure with no code")
            })),
        }
    }

    fn died(&mut self, reason: String) -> MacroError {
        let status = self.child.try_wait().ok().flatten();
        let code = match status {
            Some(status) => match status.code() {
                Some(code) => format!("exit status {code}"),
                None => "a signal".to_owned(),
            },
            None => "no status yet".to_owned(),
        };
        MacroError::new(
            ErrorCode::HostExited,
            format!(
                "the proc-macro host `{}` died while answering ({reason}; {code})",
                self.path.display()
            ),
        )
    }
}

impl Drop for HostProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_round_trips_through_the_line_protocol() {
        let request = Request::derive("/tmp/libhello_derive.so", "Greeting", "struct Greeter;");
        let fields = json::parse_object(&request.to_json(7)).expect("a flat object");
        assert_eq!(json::field(&fields, "seq"), Some("7"));
        assert_eq!(json::field(&fields, "op"), Some("derive"));
        assert_eq!(json::field(&fields, "dylib"), Some("/tmp/libhello_derive.so"));
        assert_eq!(json::field(&fields, "kind"), Some("derive"));
        assert_eq!(json::field(&fields, "name"), Some("Greeting"));
        assert_eq!(json::field(&fields, "input"), Some("struct Greeter;"));
    }

    #[test]
    fn a_line_without_the_requests_seq_is_not_its_answer() {
        let answer = "{\"seq\":12,\"ok\":true,\"tokens\":\"fn main () { }\"}";
        assert!(Response::parse_for(answer, 12).is_some(), "the answer to request 12 was not recognised");
        assert!(Response::parse_for(answer, 11).is_none(), "an answer to another request was accepted");
        assert!(Response::parse_for("chatty says hi", 12).is_none(), "a macro's own println! was read as an answer");
        assert!(Response::parse_for("{\"ok\":true}", 12).is_none(), "an untagged object was read as an answer");
    }

    #[test]
    fn a_success_response_carries_tokens_and_readings() {
        let line = "{\"ok\":true,\"tokens\":\"fn main () { }\",\"peak_vm_hwm_kb\":4100,\"load_vm_hwm_kb\":3900}";
        let response = Response::parse(line).expect("parses");
        assert!(response.ok);
        assert_eq!(response.tokens.as_deref(), Some("fn main () { }"));
        assert_eq!(response.peak_vm_hwm_kb, Some(4100));
        assert_eq!(response.load_vm_hwm_kb, Some(3900));
        assert_eq!(response.vm_rss_kb, None);
        assert!(response.error.is_none());
    }

    #[test]
    fn a_refusal_response_carries_its_code_and_names() {
        let line = "{\"ok\":false,\"code\":\"host/macro-panicked\",\"message\":\"panicked: boom\",\"crate\":\"hello_derive\",\"macro\":\"Panicky\"}";
        let response = Response::parse(line).expect("parses");
        assert!(!response.ok);
        let error = response.error.expect("an error");
        assert_eq!(error.code, ErrorCode::Panicked);
        assert_eq!(error.krate.as_deref(), Some("hello_derive"));
        assert_eq!(error.macro_name.as_deref(), Some("Panicky"));
        assert_eq!(error.message, "panicked: boom");
    }
}
