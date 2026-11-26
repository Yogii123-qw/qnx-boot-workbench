//! Self-contained HTML audit report: one file, no external requests,
//! light and dark themes via prefers-color-scheme.

use crate::audit::{AuditReport, Severity};
use crate::image::{ImageModel, OwnedKind, compress_name, endian_name};

fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn severity_class(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "sev-error",
        Severity::Warning => "sev-warning",
        Severity::Note => "sev-note",
    }
}

/// Render the full HTML report for an audited image.
pub fn render_report(model: &ImageModel, report: &AuditReport, image_path: &str) -> String {
    let verdict = if report.has_errors() {
        ("Needs work", "verdict-bad")
    } else if report.warning_count > 0 {
        ("Boots, with warnings", "verdict-warn")
    } else {
        ("Healthy", "verdict-good")
    };

    let mut facts = String::new();
    if let Some(parsed) = &model.parsed {
        let compress = parsed
            .startup
            .map(|s| compress_name(s.compress))
            .unwrap_or("none");
        let endian = endian_name(parsed.endian);
        facts.push_str(&format!(
            "<tr><td>File</td><td>{}</td></tr>\n",
            esc(image_path)
        ));
        facts.push_str(&format!(
            "<tr><td>Size</td><td>{} bytes</td></tr>\n",
            model.raw.len()
        ));
        facts.push_str(&format!("<tr><td>Byte order</td><td>{endian}</td></tr>\n"));
        facts.push_str(&format!(
            "<tr><td>Compression</td><td>{compress}</td></tr>\n"
        ));
        facts.push_str(&format!(
            "<tr><td>Entries</td><td>{}</td></tr>\n",
            parsed.entries.len()
        ));
        facts.push_str(&format!(
            "<tr><td>Mountpoint</td><td>{}</td></tr>\n",
            esc(&parsed.header.mountpoint)
        ));
        if let Some(c) = parsed.image_checksum {
            facts.push_str(&format!(
                "<tr><td>Filesystem checksum</td><td>{}</td></tr>\n",
                if c.valid() { "valid" } else { "MISMATCH" }
            ));
        }
        if let Some(c) = parsed.startup_checksum {
            facts.push_str(&format!(
                "<tr><td>Startup checksum</td><td>{}</td></tr>\n",
                if c.valid() { "valid" } else { "MISMATCH" }
            ));
        }
    } else {
        facts.push_str(&format!(
            "<tr><td>File</td><td>{}</td></tr>\n",
            esc(image_path)
        ));
        facts.push_str(&format!(
            "<tr><td>Size</td><td>{} bytes</td></tr>\n",
            model.raw.len()
        ));
        facts.push_str("<tr><td>Status</td><td>could not be fully parsed</td></tr>\n");
    }

    let mut findings_html = String::new();
    if report.findings.is_empty() {
        findings_html.push_str("<p class=\"empty\">No findings. Every audit rule passed.</p>\n");
    } else {
        for finding in &report.findings {
            findings_html.push_str(&format!(
                "<article class=\"finding {}\">\n<h3><span class=\"badge\">{}</span> {} <code>{}</code></h3>\n<p>{}</p>\n<p class=\"fix\"><strong>Fix:</strong> {}</p>\n</article>\n",
                severity_class(finding.severity),
                finding.severity.as_str(),
                esc(&finding.title),
                esc(finding.id),
                esc(&finding.evidence),
                esc(&finding.fix),
            ));
        }
    }

    let mut entries_html = String::new();
    if let Some(parsed) = &model.parsed {
        entries_html.push_str("<table class=\"entries\">\n<thead><tr><th>Path</th><th>Type</th><th>Mode</th><th>UID</th><th>GID</th><th>Size</th></tr></thead>\n<tbody>\n");
        for entry in &parsed.entries {
            let size = match &entry.kind {
                OwnedKind::File { size, .. } => size.to_string(),
                OwnedKind::Symlink { target } => format!("-> {target}"),
                _ => "-".to_string(),
            };
            let path = if entry.path.is_empty() {
                "/".to_string()
            } else {
                entry.path.clone()
            };
            entries_html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{:o}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                esc(&path),
                entry.kind.type_name(),
                entry.mode,
                entry.uid,
                entry.gid,
                esc(&size),
            ));
        }
        entries_html.push_str("</tbody>\n</table>\n");
    }

    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>QNX Boot Workbench audit report</title>
<style>
:root {{
  --bg: #f6f7f9;
  --surface: #ffffff;
  --surface-muted: #eceef1;
  --text: #17191c;
  --muted: #5b6068;
  --border: #d9dce0;
  --accent: #0b5fff;
  --good: #0a7d33;
  --warn: #9a6200;
  --bad: #c01f2e;
  --radius: 16px;
  --radius-sm: 10px;
}}
@media (prefers-color-scheme: dark) {{
  :root {{
    --bg: #101214;
    --surface: #1a1d20;
    --surface-muted: #23272b;
    --text: #e8eaec;
    --muted: #9aa0a8;
    --border: #33383d;
    --accent: #6ea8ff;
    --good: #4cc27a;
    --warn: #e0a63c;
    --bad: #ff6b76;
  }}
}}
* {{ box-sizing: border-box; }}
body {{ margin: 0; background: var(--bg); color: var(--text); font-family: Inter, "Plus Jakarta Sans", system-ui, -apple-system, "Segoe UI", sans-serif; line-height: 1.5; }}
main {{ max-width: 960px; margin: 0 auto; padding: 24px 16px 64px; }}
header {{ background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 24px; }}
h1 {{ margin: 0 0 4px; font-size: 24px; }}
.subtitle {{ color: var(--muted); margin: 0 0 16px; }}
.verdict {{ display: inline-block; padding: 6px 12px; border-radius: 999px; font-weight: 600; }}
.verdict-good {{ background: color-mix(in srgb, var(--good) 15%, transparent); color: var(--good); }}
.verdict-warn {{ background: color-mix(in srgb, var(--warn) 15%, transparent); color: var(--warn); }}
.verdict-bad {{ background: color-mix(in srgb, var(--bad) 15%, transparent); color: var(--bad); }}
.counts {{ display: flex; gap: 12px; flex-wrap: wrap; margin-top: 16px; }}
.count {{ background: var(--surface-muted); border-radius: var(--radius-sm); padding: 10px 14px; }}
.count b {{ font-size: 20px; display: block; }}
.count span {{ color: var(--muted); font-size: 13px; }}
section {{ margin-top: 24px; }}
h2 {{ font-size: 18px; margin: 0 0 12px; }}
.card {{ background: var(--surface); border: 1px solid var(--border); border-radius: var(--radius); padding: 20px; }}
table {{ width: 100%; border-collapse: collapse; font-size: 14px; }}
td, th {{ text-align: left; padding: 8px 10px; border-bottom: 1px solid var(--border); vertical-align: top; }}
th {{ color: var(--muted); font-weight: 600; }}
tr:last-child td {{ border-bottom: none; }}
.finding {{ background: var(--surface); border: 1px solid var(--border); border-left: 4px solid var(--muted); border-radius: var(--radius-sm); padding: 16px; margin-bottom: 12px; }}
.finding h3 {{ margin: 0 0 8px; font-size: 15px; }}
.finding p {{ margin: 4px 0; }}
.sev-error {{ border-left-color: var(--bad); }}
.sev-warning {{ border-left-color: var(--warn); }}
.sev-note {{ border-left-color: var(--accent); }}
.badge {{ display: inline-block; font-size: 11px; text-transform: uppercase; letter-spacing: 0.04em; padding: 2px 8px; border-radius: 999px; background: var(--surface-muted); color: var(--muted); }}
.sev-error .badge {{ background: color-mix(in srgb, var(--bad) 15%, transparent); color: var(--bad); }}
.sev-warning .badge {{ background: color-mix(in srgb, var(--warn) 15%, transparent); color: var(--warn); }}
.sev-note .badge {{ background: color-mix(in srgb, var(--accent) 15%, transparent); color: var(--accent); }}
.fix {{ color: var(--muted); }}
.empty {{ color: var(--muted); }}
.entries {{ display: block; overflow-x: auto; }}
footer {{ color: var(--muted); font-size: 13px; margin-top: 32px; }}
code {{ font-family: "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 0.9em; }}
</style>
</head>
<body>
<main>
<header>
<h1>QNX Boot Workbench audit report</h1>
<p class="subtitle">Generated by <code>qnx-boot audit</code> for <code>{image}</code></p>
<span class="verdict {verdict_class}">{verdict_text}</span>
<div class="counts">
<div class="count"><b>{errors}</b><span>errors</span></div>
<div class="count"><b>{warnings}</b><span>warnings</span></div>
<div class="count"><b>{notes}</b><span>notes</span></div>
</div>
</header>
<section>
<h2>Image facts</h2>
<div class="card"><table>
{facts}
</table></div>
</section>
<section>
<h2>Findings</h2>
{findings}
</section>
<section>
<h2>Entries</h2>
<div class="card">
{entries}
</div>
</section>
<footer>QNX Boot Workbench. Built for the QNX Global Hackathon 2026. QNX is a trademark of BlackBerry Limited.</footer>
</main>
</body>
</html>
"#,
        image = esc(image_path),
        verdict_text = verdict.0,
        verdict_class = verdict.1,
        errors = report.error_count,
        warnings = report.warning_count,
        notes = report.note_count,
        facts = facts,
        findings = findings_html,
        entries = entries_html,
    )
}
