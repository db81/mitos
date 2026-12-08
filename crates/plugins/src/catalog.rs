use std::{collections::BTreeMap, fmt::Write as _, path::Path};

use anyhow::{ensure, Context as _, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::{
    read_bounded,
    runtime::{catalog_bindings as bindings, motion_catalog_bindings as motion_bindings},
    valid_identifier, CharMotion, Command, CommandContext, CommandEvent, Motion, Process, Runnable,
};

pub(super) const FILE_NAME: &str = "commands.toml";
const MAX_CATALOG_BYTES: u64 = 64 * 1024;
const MAX_COMMANDS: usize = 256;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Catalog {
    pub digest: String,
    pub commands: BTreeMap<String, Command>,
}

impl Catalog {
    pub fn from_guest(
        bytes: &[u8],
        descriptions: Vec<bindings::Command>,
        motions: Vec<motion_bindings::Motion>,
    ) -> Result<Self> {
        ensure!(
            descriptions.len() + motions.len() <= MAX_COMMANDS,
            "too many plugin commands"
        );
        let mut commands = BTreeMap::new();
        for description in descriptions {
            let bindings::Command {
                name,
                description,
                when,
                action,
                on,
            } = description;
            let selections = matches!(action, bindings::Action::Selections);
            let buffer = matches!(action, bindings::Action::Buffer);
            let (process, runnable) = match action {
                bindings::Action::Tool(tool) => {
                    let runnable = tool
                        .runnable
                        .map(|runnable| {
                            Ok::<_, anyhow::Error>(Runnable {
                                kind: runnable.kind,
                                name: regex::Regex::new(&runnable.name).with_context(|| {
                                    format!("invalid runnable pattern for '{name}'")
                                })?,
                            })
                        })
                        .transpose()?;
                    (
                        Some(Process {
                            program: tool.program,
                            args: tool.args,
                        }),
                        runnable,
                    )
                }
                _ => (None, None),
            };
            let command = Command {
                description,
                selections,
                buffer,
                motion: None,
                when: when.map(|context| CommandContext {
                    language: context.language,
                    file_suffix: context.file_suffix,
                }),
                on: on
                    .into_iter()
                    .map(|event| match event {
                        bindings::Event::DocumentOpen => CommandEvent::DocumentOpen,
                        bindings::Event::PostSave => CommandEvent::PostSave,
                    })
                    .collect(),
                process,
                runnable,
            };
            ensure!(
                !commands.contains_key(&name),
                "duplicate plugin command '{name}'"
            );
            commands.insert(name, command);
        }
        for motion in motions {
            let name = motion.name;
            ensure!(
                !commands.contains_key(&name),
                "duplicate plugin command '{name}'"
            );
            commands.insert(
                name,
                Command {
                    description: motion.description,
                    selections: false,
                    buffer: false,
                    on: Vec::new(),
                    process: None,
                    when: motion.when.map(|context| CommandContext {
                        language: context.language,
                        file_suffix: context.file_suffix,
                    }),
                    runnable: None,
                    motion: Some(Motion {
                        multi_selection: motion.multi_selection.map(|motion| match motion {
                            motion_bindings::CharMotion::Forward => CharMotion::Forward,
                            motion_bindings::CharMotion::Backward => CharMotion::Backward,
                            motion_bindings::CharMotion::ForwardTill => CharMotion::ForwardTill,
                            motion_bindings::CharMotion::BackwardTill => CharMotion::BackwardTill,
                        }),
                    }),
                },
            );
        }
        let catalog = Self {
            digest: digest(bytes),
            commands,
        };
        validate(&catalog.commands)?;
        Ok(catalog)
    }

    pub fn read(directory: &Path) -> Result<Self> {
        let bytes = read_bounded(&directory.join(FILE_NAME), MAX_CATALOG_BYTES)?;
        let catalog: Self = toml::from_str(std::str::from_utf8(&bytes)?)?;
        ensure!(
            catalog.digest.len() == 64
                && catalog.digest.bytes().all(|byte| byte.is_ascii_hexdigit()),
            "invalid plugin component digest"
        );
        validate(&catalog.commands)?;
        Ok(catalog)
    }

    pub fn encode(&self) -> Result<String> {
        let source = toml::to_string(self)?;
        ensure!(
            source.len() as u64 <= MAX_CATALOG_BYTES,
            "plugin command catalog exceeds {MAX_CATALOG_BYTES} bytes"
        );
        Ok(source)
    }
}

pub(super) fn digest(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for byte in digest {
        write!(hex, "{byte:02x}").expect("writing to a String is infallible");
    }
    hex
}

fn validate(commands: &BTreeMap<String, Command>) -> Result<()> {
    ensure!(
        !commands.is_empty(),
        "expected at least one command from plugin.wasm"
    );
    ensure!(commands.len() <= MAX_COMMANDS, "too many plugin commands");
    for (name, command) in commands {
        if let Some(when) = &command.when {
            ensure!(
                when.language
                    .as_deref()
                    .is_none_or(|value| !value.is_empty())
                    && when
                        .file_suffix
                        .as_deref()
                        .is_none_or(|value| !value.is_empty()),
                "'{name}' has an empty command context value"
            );
        }
        let has_runnable_arg = command.process.as_ref().is_some_and(|process| {
            process
                .args
                .iter()
                .any(|arg| arg.contains(crate::RUNNABLE_ARG))
        });
        ensure!(
            has_runnable_arg == command.runnable.is_some(),
            "'{name}' must declare runnable together with a process argument using {}",
            crate::RUNNABLE_ARG
        );
        if let Some(runnable) = &command.runnable {
            ensure!(
                !runnable.kind.is_empty(),
                "'{name}' has an empty runnable kind"
            );
        }
        ensure!(valid_identifier(name), "invalid command name '{name}'");
        if command.motion.is_some() {
            ensure!(
                !command.selections && !command.buffer && command.process.is_none(),
                "'{name}' motion has its own input and cannot use selections, buffer, or a process"
            );
        }
        ensure!(
            !command.description.trim().is_empty(),
            "missing description for '{name}'"
        );
        ensure!(
            !command.buffer || (!command.selections && command.process.is_none()),
            "'{name}' cannot use buffer with selections or process"
        );
        if !command.on.is_empty() {
            ensure!(
                command
                    .when
                    .as_ref()
                    .is_some_and(|when| when.language.is_some()),
                "'{name}' event handlers must specify when.language"
            );
            ensure!(
                command.buffer || (command.process.is_some() && command.runnable.is_none()),
                "'{name}' event handlers require a buffer command or a tool without a runnable"
            );
        }
        if let Some(process) = &command.process {
            ensure!(
                !command.selections,
                "'{name}' cannot use both process and selections"
            );
            ensure!(
                process
                    .program
                    .bytes()
                    .next()
                    .is_some_and(|byte| byte.is_ascii_alphanumeric())
                    && process
                        .program
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte)),
                "'{name}' process must name an executable on PATH"
            );
        }
    }
    Ok(())
}
