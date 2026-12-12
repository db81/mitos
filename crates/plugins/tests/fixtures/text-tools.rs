wit_bindgen::generate!({ path: "wit", world: "fixture" });

use exports::mitos::plugin::{buffer_commands, command_catalog, commands, tool_results};

struct TextTools;

impl command_catalog::Guest for TextTools {
    fn describe_commands() -> Vec<command_catalog::Command> {
        use command_catalog::{Action, Command, Context, Event, Process, Runnable};

        vec![
            Command {
                name: "wrap".into(),
                description: "Wrap each selection in delimiters.".into(),
                action: Action::Selections,
                when: None,
                on: vec![],
            },
            Command {
                name: "invalid".into(),
                description: "Return an error.".into(),
                action: Action::Selections,
                when: None,
                on: vec![],
            },
            Command {
                name: "run".into(),
                description: "Run a matching function.".into(),
                action: Action::Tool(Process {
                    program: "go".into(),
                    args: vec!["test".into(), "-run=^${runnable}$".into()],
                    runnable: Some(Runnable {
                        kind: "function".into(),
                        name: "^Test".into(),
                    }),
                }),
                when: Some(Context {
                    language: Some("go".into()),
                    file_suffix: Some("_test.go".into()),
                }),
                on: vec![],
            },
            Command {
                name: "lint".into(),
                description: "Inspect the document on open.".into(),
                action: Action::Buffer,
                when: Some(Context {
                    language: Some("json".into()),
                    file_suffix: None,
                }),
                on: vec![Event::DocumentOpen],
            },
        ]
    }
}

impl commands::Guest for TextTools {
    fn run(input: commands::Request) -> Result<commands::Response, String> {
        if input.name != "wrap" {
            return Err(format!("unknown command '{}'", input.name));
        }
        let selections = input.selections.ok_or("wrap requires selections")?;
        let left = input.args.first().map_or("[", String::as_str);
        let right = input.args.get(1).map_or("]", String::as_str);
        let mut replacements = commands::Replacements {
            text: String::new(),
            byte_lengths: Vec::new(),
        };
        for selection in &selections {
            replacements.text.push_str(left);
            replacements.text.push_str(selection);
            replacements.text.push_str(right);
            replacements
                .byte_lengths
                .push((left.len() + selection.len() + right.len()) as u32);
        }
        Ok(commands::Response {
            status: Some(format!("Wrapped {} selections", selections.len())),
            replace_selections: Some(replacements),
        })
    }
}

impl tool_results::Guest for TextTools {
    fn analyze(_: String, _: tool_results::ProcessOutput) -> Result<tool_results::Report, String> {
        Ok(tool_results::Report {
            status: String::new(),
            diagnostics: mitos::plugin::diagnostics::Batch {
                text: String::new(),
                entries: Vec::new(),
            },
        })
    }
}

impl buffer_commands::Guest for TextTools {
    fn run(_: buffer_commands::Request) -> Result<buffer_commands::Response, String> {
        Ok(buffer_commands::Response {
            status: None,
            edits: None,
            diagnostics: None,
        })
    }
}

export!(TextTools);
