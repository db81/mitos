mod output;

wit_bindgen::generate!({ path: "wit", world: "tool-plugin" });

use exports::mitos::plugin::{
    command_catalog,
    tool_results::{Guest, ProcessOutput, Report},
};
use mitos::plugin::diagnostics::{Batch, Entry, FilePosition, Location, Severity};

struct GoTests;

impl command_catalog::Guest for GoTests {
    fn describe_commands() -> Vec<command_catalog::Command> {
        use command_catalog::{Action, Command, Context, Process, Runnable};

        let command = |name: &str, description: &str, nearest| {
            let mut args = vec![
                "test".into(),
                "-json".into(),
                "-count=1".into(),
                "-timeout=90s".into(),
            ];
            if nearest {
                args.push("-run=^${runnable}$".into());
            }
            args.push(".".into());
            Command {
                name: name.into(),
                description: description.into(),
                action: Action::Tool(Process {
                    program: "go".into(),
                    args,
                    runnable: nearest.then(|| Runnable {
                        kind: "function".into(),
                        name: r"^Test([^\p{Ll}]|$)".into(),
                    }),
                }),
                when: Some(Context {
                    language: Some("go".into()),
                    file_suffix: nearest.then(|| "_test.go".into()),
                }),
                on: vec![],
            }
        };

        vec![
            command(
                "test",
                "Run the current Go package's tests and annotate failures.",
                false,
            ),
            command(
                "test-nearest",
                "Run the Go test under the cursor and annotate failures.",
                true,
            ),
        ]
    }
}

impl Guest for GoTests {
    fn analyze(name: String, result: ProcessOutput) -> Result<Report, String> {
        if !matches!(name.as_str(), "test" | "test-nearest") {
            return Err(format!("unknown Go test command '{name}'"));
        }
        if result.exit_code == Some(0) {
            return Ok(Report {
                status: "Go tests passed".into(),
                diagnostics: Batch {
                    text: String::new(),
                    entries: Vec::new(),
                },
            });
        }
        let findings = output::findings(&result.stdout, &result.stderr);
        let status = if findings.is_empty() {
            let detail = result.stderr.lines().find(|line| !line.trim().is_empty());
            detail
                .map(|line| {
                    format!(
                        "Go tests failed: {}",
                        &line[..line.floor_char_boundary(256)]
                    )
                })
                .unwrap_or_else(|| "Go tests failed without a source location".into())
        } else {
            format!("Go tests failed at {} source locations", findings.len())
        };
        let mut diagnostics = Batch {
            text: String::new(),
            entries: Vec::with_capacity(findings.len()),
        };
        for finding in findings {
            diagnostics.text.push_str(&finding.file);
            diagnostics.text.push_str(&finding.message);
            diagnostics.entries.push(Entry {
                location: Location::File(FilePosition {
                    file_byte_length: finding.file.len() as u32,
                    line: finding.line,
                    column: finding.column,
                }),
                severity: Severity::Error,
                message_byte_length: finding.message.len() as u32,
            });
        }
        Ok(Report {
            status,
            diagnostics,
        })
    }
}

export!(GoTests);
