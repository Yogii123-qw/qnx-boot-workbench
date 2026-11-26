//! mkifs buildfile parser and linter (QNX 8.0 grammar).
//!
//! Hand-written recursive-descent over lines. No host files are read
//! and mkifs is never invoked; the linter works on the text alone.

/// One attribute from a `[...]` block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attr {
    Bool {
        name: String,
        enabled: bool,
        conditional: bool,
    },
    Value {
        name: String,
        value: String,
        conditional: bool,
    },
}

impl Attr {
    pub fn name(&self) -> &str {
        match self {
            Attr::Bool { name, .. } => name,
            Attr::Value { name, .. } => name,
        }
    }
    pub fn is_virtual(&self) -> bool {
        self.name() == "virtual"
    }
    pub fn is_script(&self) -> bool {
        matches!(self, Attr::Bool { name, enabled: true, .. } if name == "script")
    }
}

/// A file specification after the attribute block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileSpec {
    /// Bare host path.
    Path { host: String },
    /// target_path=host_path.
    Target { target: String, host: String },
    /// target_path={inline contents}.
    Inline { target: String, contents: String },
}

impl FileSpec {
    pub fn target_path(&self) -> Option<&str> {
        match self {
            FileSpec::Path { .. } => None,
            FileSpec::Target { target, .. } => Some(target),
            FileSpec::Inline { target, .. } => Some(target),
        }
    }
}

#[derive(Debug, Clone)]
pub struct BuildEntry {
    pub line: usize,
    pub attrs: Vec<Attr>,
    pub spec: FileSpec,
}

#[derive(Debug, Clone)]
pub struct BuildDiagnostic {
    pub code: &'static str,
    pub line: usize,
    pub message: String,
    pub hint: String,
}

impl BuildDiagnostic {
    fn new(code: &'static str, line: usize, message: String, hint: &str) -> Self {
        BuildDiagnostic {
            code,
            line,
            message,
            hint: hint.to_string(),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct Buildfile {
    pub entries: Vec<BuildEntry>,
    pub diagnostics: Vec<BuildDiagnostic>,
}

const BOOL_ATTRS: &[&str] = &[
    "autolink",
    "big_pages",
    "bigendian",
    "compress",
    "dupignore",
    "followlink",
    "ifs_csa",
    "include",
    "keeplinked",
    "optional",
    "page_align",
    "raw",
    "script",
];

const VALUE_ATTRS: &[&str] = &[
    "autoso",
    "cd",
    "chain",
    "cksum",
    "dperms",
    "drop",
    "filter",
    "gid",
    "image",
    "keepsection",
    "linker",
    "module",
    "mount",
    "mtime",
    "pagesizes",
    "perms",
    "phys_align",
    "physical",
    "prefix",
    "ram",
    "search",
    "sha256",
    "sha512",
    "type",
    "uid",
    "virtual",
];

const KNOWN_BOOTFILES: &[&str] = &[
    "binary",
    "bios",
    "elf",
    "kpi",
    "multiboot",
    "raw",
    "srec",
    "uefi",
];

const KNOWN_CPUS: &[&str] = &["aarch64le", "x86_64"];

/// One unsupported construct found in a [+script] file.
#[derive(Debug, Clone)]
pub struct ScriptViolation {
    pub line: usize,
    pub text: String,
    pub what: &'static str,
}

/// Scan script text for constructs procnto cannot run. Shared by the
/// image audit (SCRIPT_UNSAFE) and the buildfile linter
/// (BF_SCRIPT_CONSTRUCT).
pub fn script_violations(text: &str) -> Vec<ScriptViolation> {
    let mut out = Vec::new();
    for (idx, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let body = match trimmed.strip_prefix('[') {
            Some(rest) => match rest.find(']') {
                Some(end) => rest[end + 1..].trim_start(),
                None => trimmed,
            },
            None => trimmed,
        };
        if body.is_empty() {
            continue;
        }
        let what = if body.contains('|')
            || body.contains('>')
            || body.contains('<')
            || body.contains("$(")
            || body.contains('`')
            || body.contains("&&")
            || body.contains("||")
        {
            Some("pipe, redirection, subshell, or command chaining")
        } else if ["if ", "for ", "while ", "until ", "case "]
            .iter()
            .any(|kw| body.starts_with(kw))
        {
            Some("branch or loop")
        } else if body
            .split_whitespace()
            .skip(1)
            .any(|word| word.contains('/') && (word.contains('*') || word.contains('?')))
        {
            Some("filename glob")
        } else {
            None
        };
        if let Some(what) = what {
            out.push(ScriptViolation {
                line: idx + 1,
                text: body.to_string(),
                what,
            });
        }
    }
    out
}

/// Split bracket content into tokens, keeping double-quoted spans whole.
fn split_attr_tokens(content: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    for ch in content.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                cur.push(ch);
            }
            c if c.is_whitespace() && !in_quotes => {
                if !cur.is_empty() {
                    tokens.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        tokens.push(cur);
    }
    tokens
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// Parse one attribute token into an Attr, recording diagnostics.
fn parse_attr_token(
    token: &str,
    line: usize,
    diagnostics: &mut Vec<BuildDiagnostic>,
) -> Option<Attr> {
    let (conditional, token) = match token.strip_prefix('?') {
        Some(rest) => (true, rest),
        None => (false, token),
    };
    if let Some(name) = token.strip_prefix('+') {
        if BOOL_ATTRS.contains(&name) {
            return Some(Attr::Bool {
                name: name.to_string(),
                enabled: true,
                conditional,
            });
        }
        diagnostics.push(BuildDiagnostic::new(
            "BF_UNKNOWN_BOOL",
            line,
            format!("unknown boolean attribute +{name}"),
            "Check the spelling against the mkifs 8.0 attribute list.",
        ));
        return None;
    }
    if let Some(name) = token.strip_prefix('-') {
        if BOOL_ATTRS.contains(&name) {
            return Some(Attr::Bool {
                name: name.to_string(),
                enabled: false,
                conditional,
            });
        }
        diagnostics.push(BuildDiagnostic::new(
            "BF_UNKNOWN_BOOL",
            line,
            format!("unknown boolean attribute -{name}"),
            "Check the spelling against the mkifs 8.0 attribute list.",
        ));
        return None;
    }
    if let Some(eq) = token.find('=') {
        let name = &token[..eq];
        let value = unquote(&token[eq + 1..]);
        if VALUE_ATTRS.contains(&name) {
            if name == "type" && !["link", "fifo", "file", "dir"].contains(&value.as_str()) {
                diagnostics.push(BuildDiagnostic::new(
                    "BF_BAD_TYPE",
                    line,
                    format!("type={value} is not a known file type"),
                    "Use link, fifo, file, or dir.",
                ));
            }
            if name == "virtual" {
                check_virtual(&value, line, diagnostics);
            }
            return Some(Attr::Value {
                name: name.to_string(),
                value,
                conditional,
            });
        }
        diagnostics.push(BuildDiagnostic::new(
            "BF_UNKNOWN_ATTR",
            line,
            format!("unknown value attribute {name}="),
            "Check the spelling against the mkifs 8.0 attribute list.",
        ));
        return None;
    }
    // Bare name: only ifs_csa is documented without a sign or value.
    if token == "ifs_csa" {
        return Some(Attr::Bool {
            name: token.to_string(),
            enabled: true,
            conditional,
        });
    }
    diagnostics.push(BuildDiagnostic::new(
        "BF_UNKNOWN_ATTR",
        line,
        format!("unknown attribute {token}"),
        "Attributes are +name, -name, or name=value; check the mkifs 8.0 list.",
    ));
    None
}

fn check_virtual(value: &str, line: usize, diagnostics: &mut Vec<BuildDiagnostic>) {
    // virtual=[cpu,]bootfile [filter_args]
    let first_word = value.split_whitespace().next().unwrap_or("");
    let (cpu, bootfile) = match first_word.split_once([',', '/']) {
        Some((cpu, boot)) => (Some(cpu), boot),
        None => (None, first_word),
    };
    if let Some(cpu) = cpu
        && !KNOWN_CPUS.contains(&cpu)
    {
        diagnostics.push(BuildDiagnostic::new(
            "BF_BAD_VIRTUAL",
            line,
            format!("virtual= names unknown CPU {cpu}"),
            "Known CPUs are aarch64le and x86_64.",
        ));
    }
    if !KNOWN_BOOTFILES.contains(&bootfile) {
        diagnostics.push(BuildDiagnostic::new(
            "BF_BAD_VIRTUAL",
            line,
            format!("virtual= names unknown bootfile {bootfile}"),
            "Known bootfiles are binary, bios, elf, kpi, multiboot, raw, srec, uefi.",
        ));
    }
}

/// Strip a `#` comment from a line. A `#` only starts a comment when
/// preceded by whitespace or at the start of the line, and never inside
/// double quotes. Returns the code part and whether a comment was found
/// with no preceding space.
fn strip_comment(line: &str) -> (String, bool) {
    let mut out = String::new();
    let mut in_quotes = false;
    let mut prev: Option<char> = None;
    let mut nospace = false;
    for ch in line.chars() {
        match ch {
            '"' => {
                in_quotes = !in_quotes;
                out.push(ch);
            }
            '#' if !in_quotes => {
                match prev {
                    None => {}
                    Some(p) if p.is_whitespace() => {}
                    Some(_) => nospace = true,
                }
                break;
            }
            c => out.push(c),
        }
        prev = Some(ch);
    }
    (out, nospace)
}

/// Parse buildfile text into entries plus diagnostics.
pub fn parse_buildfile(text: &str) -> Buildfile {
    let mut result = Buildfile::default();
    let mut sticky: Vec<Attr> = Vec::new();
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let lineno = i + 1;
        let mut logical = lines[i].to_string();
        // Line continuation: backslash-newline outside inline files.
        while logical.ends_with('\\') && i + 1 < lines.len() {
            logical.pop();
            i += 1;
            logical.push_str(lines[i]);
        }
        let raw_line = logical.clone();
        let trimmed = raw_line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            i += 1;
            continue;
        }
        let (code, comment_nospace) = strip_comment(&raw_line);
        if comment_nospace {
            result.diagnostics.push(BuildDiagnostic::new(
                "BF_COMMENT_NOSPACE",
                lineno,
                "comment # has no space before it".to_string(),
                "Put a space between the command and #.",
            ));
        }
        let code = code.trim();
        if code.is_empty() {
            i += 1;
            continue;
        }

        let (attrs, rest) = parse_leading_attrs(code, lineno, &mut result.diagnostics);

        // Inline file: target={ ... } spanning lines until a lone }.
        if let Some(brace) = find_inline_open(&rest) {
            let target = rest[..brace].trim_end().trim_end_matches('=').trim();
            let after_brace = rest[brace + 1..].trim();
            if !after_brace.is_empty() {
                result.diagnostics.push(BuildDiagnostic::new(
                    "BF_INLINE_BRACE_LINE",
                    lineno,
                    "inline file content sits on the same line as {".to_string(),
                    "Put the opening brace on its own line, then the contents.",
                ));
            }
            let mut contents: Vec<String> = Vec::new();
            let mut closed = false;
            let mut j = i + 1;
            while j < lines.len() {
                let inner = lines[j];
                if inner.trim() == "}" {
                    closed = true;
                    break;
                }
                if inner.trim_end().ends_with('}') && inner.trim() != "}" {
                    result.diagnostics.push(BuildDiagnostic::new(
                        "BF_INLINE_BRACE_LINE",
                        j + 1,
                        "inline file content sits on the same line as }".to_string(),
                        "Put the closing brace on its own line.",
                    ));
                }
                contents.push(unescape_inline(inner));
                j += 1;
            }
            if !closed {
                result.diagnostics.push(BuildDiagnostic::new(
                    "BF_INLINE_BRACE_LINE",
                    lineno,
                    "inline file is never closed with }".to_string(),
                    "Close the inline file with } on its own line.",
                ));
            }
            let mut effective = sticky.clone();
            effective.extend(attrs);
            result.entries.push(BuildEntry {
                line: lineno,
                attrs: effective,
                spec: FileSpec::Inline {
                    target: target.to_string(),
                    contents: contents.join("\n"),
                },
            });
            i = if closed { j + 1 } else { lines.len() };
            continue;
        }

        let rest = rest.trim();
        if rest.is_empty() {
            // Attribute block alone: sticky for following files.
            sticky = attrs;
            i += 1;
            continue;
        }
        // Unquoted space in the file specification.
        if has_unquoted_space(rest) {
            result.diagnostics.push(BuildDiagnostic::new(
                "BF_UNQUOTED_SPACE",
                lineno,
                format!("unquoted space in file specification {rest}"),
                "Enclose a filename with spaces in double quotes.",
            ));
        }
        let spec = parse_file_spec(rest);
        let mut effective = sticky.clone();
        effective.extend(attrs);
        result.entries.push(BuildEntry {
            line: lineno,
            attrs: effective,
            spec,
        });
        i += 1;
    }

    post_checks(&mut result);
    result
}

/// Find `={` starting an inline file, outside quotes. The `=` and `{`
/// may have whitespace between them. Returns the byte index of `{`.
fn find_inline_open(code: &str) -> Option<usize> {
    let mut in_quotes = false;
    let mut prev_non_ws: Option<char> = None;
    for (idx, ch) in code.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '{' if !in_quotes && prev_non_ws == Some('=') => return Some(idx),
            c if !c.is_whitespace() => prev_non_ws = Some(c),
            _ => {}
        }
    }
    None
}

/// Inside an inline file, `\}` and `\\` are escapes.
fn unescape_inline(line: &str) -> String {
    let mut out = String::new();
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parse a leading `[attrs]` block. Returns the attributes and the rest
/// of the line after the block.
fn parse_leading_attrs(
    code: &str,
    lineno: usize,
    diagnostics: &mut Vec<BuildDiagnostic>,
) -> (Vec<Attr>, String) {
    let code = code.trim_start();
    if !code.starts_with('[') {
        return (Vec::new(), code.to_string());
    }
    // Find the matching ] honoring \] escapes.
    let mut depth = 0usize;
    let mut end: Option<usize> = None;
    let mut prev_escape = false;
    for (idx, ch) in code.char_indices() {
        if prev_escape {
            prev_escape = false;
            continue;
        }
        match ch {
            '\\' => prev_escape = true,
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    end = Some(idx);
                    break;
                }
            }
            _ => {}
        }
    }
    let Some(end) = end else {
        diagnostics.push(BuildDiagnostic::new(
            "BF_SPLIT_ATTRS",
            lineno,
            "attribute block is never closed with ]".to_string(),
            "Close the attribute list with ].",
        ));
        return (Vec::new(), code.to_string());
    };
    let inner = &code[1..end];
    if inner.contains(" =") || inner.contains("= ") {
        diagnostics.push(BuildDiagnostic::new(
            "BF_SPACE_AROUND_EQ",
            lineno,
            "spaces around = in an attribute".to_string(),
            "Write name=value with no spaces around the equals sign.",
        ));
    }
    let mut attrs = Vec::new();
    for token in split_attr_tokens(inner) {
        if let Some(attr) = parse_attr_token(&token, lineno, diagnostics) {
            attrs.push(attr);
        }
    }
    let rest = code[end + 1..].trim_start().to_string();
    // A second bracket pair on the same line is an error.
    if rest.starts_with('[') {
        diagnostics.push(BuildDiagnostic::new(
            "BF_SPLIT_ATTRS",
            lineno,
            "attributes split across two bracket pairs".to_string(),
            "Combine all attributes in one pair of square brackets.",
        ));
    }
    (attrs, rest)
}

fn has_unquoted_space(spec: &str) -> bool {
    let mut in_quotes = false;
    for ch in spec.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            c if c.is_whitespace() && !in_quotes => return true,
            _ => {}
        }
    }
    false
}

fn parse_file_spec(rest: &str) -> FileSpec {
    // target=host split on the first unquoted =.
    let mut in_quotes = false;
    let mut eq: Option<usize> = None;
    for (idx, ch) in rest.char_indices() {
        match ch {
            '"' => in_quotes = !in_quotes,
            '=' if !in_quotes => {
                eq = Some(idx);
                break;
            }
            _ => {}
        }
    }
    match eq {
        Some(idx) => FileSpec::Target {
            target: unquote(rest[..idx].trim()),
            host: unquote(rest[idx + 1..].trim()),
        },
        None => FileSpec::Path {
            host: unquote(rest.trim()),
        },
    }
}

/// Whole-buildfile checks that need more than one line of context.
fn post_checks(result: &mut Buildfile) {
    let has_virtual = result
        .entries
        .iter()
        .any(|e| e.attrs.iter().any(|a| a.is_virtual()));
    if !has_virtual {
        result.diagnostics.push(BuildDiagnostic::new(
            "BF_NO_VIRTUAL",
            1,
            "no [virtual=...] bootstrap entry".to_string(),
            "Add a virtual bootstrap file that lists startup-* first and procnto last.",
        ));
    }

    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for entry in &result.entries {
        if let Some(target) = entry.spec.target_path() {
            if let Some(first) = seen.get(target) {
                result.diagnostics.push(BuildDiagnostic::new(
                    "BF_DUP_TARGET",
                    entry.line,
                    format!("target path {target} is already written by line {first}"),
                    "Give each target path exactly one entry.",
                ));
            } else {
                seen.insert(target.to_string(), entry.line);
            }
        }
    }

    for entry in &result.entries {
        if entry.attrs.iter().any(|a| a.is_virtual())
            && let FileSpec::Inline { contents, .. } = &entry.spec
        {
            check_bootstrap(contents, entry.line, &mut result.diagnostics);
        }
        if entry.attrs.iter().any(|a| a.is_script())
            && let FileSpec::Inline { contents, .. } = &entry.spec
        {
            for v in script_violations(contents) {
                result.diagnostics.push(BuildDiagnostic::new(
                    "BF_SCRIPT_CONSTRUCT",
                    entry.line,
                    format!("script line {} uses {}: {}", v.line, v.what, v.text),
                    "Script files support plain commands only: no pipes, redirection, branches, loops, or globs.",
                ));
            }
        }
    }
}

/// A word of the form VAR=value, used for PATH= and LD_LIBRARY_PATH=
/// prefixes in bootstrap files.
fn is_var_assignment(word: &str) -> bool {
    let Some(eq) = word.find('=') else {
        return false;
    };
    let name = &word[..eq];
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && name
            .chars()
            .next()
            .map(|c| c.is_ascii_alphabetic() || c == '_')
            .unwrap_or(false)
}

/// A virtual bootstrap file must list a startup-* program first and
/// procnto last (ignoring blank lines, comments, and VAR=value lines).
fn check_bootstrap(contents: &str, base_line: usize, diagnostics: &mut Vec<BuildDiagnostic>) {
    let mut executables: Vec<&str> = Vec::new();
    for line in contents.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        // The executable is the first word that is not a VAR=value
        // assignment (PATH=... and LD_LIBRARY_PATH=... prefix procnto).
        let executable = t.split_whitespace().find(|word| !is_var_assignment(word));
        match executable {
            Some(exe) => executables.push(exe),
            None => continue,
        }
    }
    if executables.is_empty() {
        diagnostics.push(BuildDiagnostic::new(
            "BF_BOOTSTRAP_ORDER",
            base_line,
            "virtual bootstrap file lists no executables".to_string(),
            "List the startup-* program first and procnto last.",
        ));
        return;
    }
    let first = executables.first().copied().unwrap_or("");
    let last = executables.last().copied().unwrap_or("");
    let first_ok = first
        .split_whitespace()
        .next()
        .map(|w| {
            let base = w.rsplit('/').next().unwrap_or(w);
            base.starts_with("startup-")
        })
        .unwrap_or(false);
    let last_ok = last
        .split_whitespace()
        .next()
        .map(|w| {
            let base = w.rsplit('/').next().unwrap_or(w);
            base == "procnto" || base.starts_with("procnto.")
        })
        .unwrap_or(false);
    if !first_ok || !last_ok {
        diagnostics.push(BuildDiagnostic::new(
            "BF_BOOTSTRAP_ORDER",
            base_line,
            format!("bootstrap runs {first} first and {last} last"),
            "The first bootstrap executable must be startup-*, the last must be procnto.",
        ));
    }
}
