//! The files that katai puts into a coding agent, and the path at which each of them
//! goes in each agent. The binary holds the files of the skills as the agent gets
//! them. Of a subagent it holds a definition in YAML, and the file is rendered from it
//! in the form of each agent.

use std::collections::BTreeMap;
use std::env;
use std::path::PathBuf;

use yaml_edit::Scalar;

use crate::adapter::{AgentFolders, CodingAgent, SubagentDefinition};
use crate::event::Sha256Hex;
use crate::files::{
    FileError, PathOverrides, UserBaseFolders, canonicalize_existing_prefix, canonicalize_parent,
    filter_non_empty, make_absolute, to_slash,
};
use crate::settings::parse_strict_yaml;

#[cfg(test)]
mod tests;

/// A file below `skills/` that the compiler put into the binary.
struct EmbeddedFile {
    /// The path below `skills/`, as `katai-start/SKILL.md`.
    path: &'static str,
    text: &'static str,
}

/// Every file of a skill that an install writes. A test compares the list with
/// the folder `skills/`.
const SKILL_FILES: &[EmbeddedFile] = &[
    EmbeddedFile {
        path: "katai-setup/SKILL.md",
        text: include_str!("../../../skills/katai-setup/SKILL.md"),
    },
    EmbeddedFile {
        path: "katai-setup/agents/openai.yaml",
        text: include_str!("../../../skills/katai-setup/agents/openai.yaml"),
    },
    EmbeddedFile {
        path: "katai-standards/SKILL.md",
        text: include_str!("../../../skills/katai-standards/SKILL.md"),
    },
    EmbeddedFile {
        path: "katai-standards/code.md",
        text: include_str!("../../../skills/katai-standards/code.md"),
    },
    EmbeddedFile {
        path: "katai-standards/comments.md",
        text: include_str!("../../../skills/katai-standards/comments.md"),
    },
    EmbeddedFile {
        path: "katai-standards/documents.md",
        text: include_str!("../../../skills/katai-standards/documents.md"),
    },
    EmbeddedFile {
        path: "katai-standards/knowledge.md",
        text: include_str!("../../../skills/katai-standards/knowledge.md"),
    },
    EmbeddedFile {
        path: "katai-standards/names.md",
        text: include_str!("../../../skills/katai-standards/names.md"),
    },
    EmbeddedFile {
        path: "katai-standards/tests.md",
        text: include_str!("../../../skills/katai-standards/tests.md"),
    },
    EmbeddedFile {
        path: "katai-start/SKILL.md",
        text: include_str!("../../../skills/katai-start/SKILL.md"),
    },
    EmbeddedFile {
        path: "katai-start/agents/openai.yaml",
        text: include_str!("../../../skills/katai-start/agents/openai.yaml"),
    },
];

/// The definition of every subagent, from which an install writes a file in the
/// form of each agent. A test compares the list with the folder
/// `skills/subagents/`.
const SUBAGENT_FILES: &[EmbeddedFile] = &[
    EmbeddedFile {
        path: "subagents/attacker.yaml",
        text: include_str!("../../../skills/subagents/attacker.yaml"),
    },
    EmbeddedFile {
        path: "subagents/auditor.yaml",
        text: include_str!("../../../skills/subagents/auditor.yaml"),
    },
    EmbeddedFile {
        path: "subagents/cold-reader.yaml",
        text: include_str!("../../../skills/subagents/cold-reader.yaml"),
    },
    EmbeddedFile {
        path: "subagents/explorer.yaml",
        text: include_str!("../../../skills/subagents/explorer.yaml"),
    },
];

/// Decides which folders the files of the agent `a` lie below. Where `o` names a
/// home, they are in that home. Otherwise they are in the account's home folder,
/// and `variable`, the value of the agent's own variable, can move the agent's own
/// folder. Fails with `NoUserHomeFolder` where the
/// system names no home folder, and with `Io` where a relative path cannot be
/// made absolute.
fn choose_agent_folders(
    a: CodingAgent,
    o: &PathOverrides,
    variable: Option<PathBuf>,
    base_folders: Option<&UserBaseFolders>,
) -> Result<AgentFolders, FileError> {
    // The variable of the agent does not count here, because an install below a
    // home that the owner names, as for a trial, must not reach the agent's real
    // configuration.
    if let Some(h) = o.home() {
        return Ok(AgentFolders {
            home_folder: h.to_path_buf(),
            config_folder: h.join(a.default_config_folder_name()),
        });
    }
    let home_folder = base_folders
        .ok_or(FileError::NoUserHomeFolder)?
        .home_folder
        .clone();
    let config_folder = match filter_non_empty(variable) {
        Some(v) => make_absolute(&v)?,
        None => home_folder.join(a.default_config_folder_name()),
    };
    Ok(AgentFolders {
        home_folder,
        config_folder,
    })
}

/// Reads the agent's own variable and returns the folders of
/// `choose_agent_folders`. Fails as it does.
pub fn read_agent_folders(
    a: CodingAgent,
    o: &PathOverrides,
    base_folders: Option<&UserBaseFolders>,
) -> Result<AgentFolders, FileError> {
    let variable = env::var_os(a.config_folder_variable()).map(PathBuf::from);
    choose_agent_folders(a, o, variable, base_folders)
}

/// Returns the folder that holds the rule files of the standards in the agent `a`, as
/// `/home/ada/.claude/skills/katai-standards`. Nothing need exist there. Links are followed,
/// so the setting that lets the agent read the folder and a task that names a file in it
/// have the same path. Fails as `canonicalize_existing_prefix` and `to_slash` do.
pub fn find_standards_folder(a: CodingAgent, f: &AgentFolders) -> Result<String, FileError> {
    let folder = a.skills_folder(f).join("katai-standards");
    to_slash(&canonicalize_existing_prefix(&folder)?)
}

/// Returns the files of the skills that the agent `a` gets.
fn select_skill_files(a: CodingAgent) -> impl Iterator<Item = &'static EmbeddedFile> {
    SKILL_FILES.iter().filter(move |f| {
        let (_, path_in_skill) = f
            .path
            .split_once('/')
            .expect("each embedded file lies in the folder of a skill");
        a.reads_skill_file(path_in_skill)
    })
}

/// Reads the YAML file `f` of a subagent. The name of the subagent is `katai-` and
/// the name of the file, and the file has a key for each other field of the
/// `SubagentDefinition`.
fn parse_subagent_definition(f: &EmbeddedFile) -> SubagentDefinition {
    // The binary holds the file, so a file of another form is a defect. A test
    // reads each of them.
    let name = f
        .path
        .strip_prefix("subagents/")
        .and_then(|p| p.strip_suffix(".yaml"))
        .expect("the file of a subagent is a YAML file in its folder");
    let y = parse_strict_yaml(f.text).expect("the file of a subagent is valid YAML");
    let keys = y
        .document()
        .and_then(|d| d.as_mapping())
        .expect("the file of a subagent has keys");
    let value_of = |key: &str| {
        keys.get(key)
            .and_then(|v| v.as_scalar().map(Scalar::as_string))
            .unwrap_or_else(|| panic!("the file of the subagent {name} has no value for `{key}`"))
    };
    SubagentDefinition {
        // In the agent the subagent stands beside the owner's own, and the prefix
        // says whose it is.
        name: format!("katai-{name}"),
        description: value_of("description"),
        reads_project_instructions: value_of("reads_project_instructions")
            .parse()
            .expect("`reads_project_instructions` of a subagent is `true` or `false`"),
        instructions: value_of("instructions"),
    }
}

/// Returns the name and the text of the file of each subagent, in the form of the
/// agent `a`.
fn render_subagent_files(a: CodingAgent) -> impl Iterator<Item = (String, String)> {
    SUBAGENT_FILES
        .iter()
        .map(move |f| a.render_subagent(&parse_subagent_definition(f)))
}

/// Returns the hash of each file that katai puts into the agent `a`. The caller
/// compares the list with the hashes of the files that an earlier install wrote,
/// so it is sorted, and two files with the same bytes give their hash twice.
pub fn hash_agent_files(a: CodingAgent) -> Vec<Sha256Hex> {
    let mut hashes: Vec<_> = select_skill_files(a)
        .map(|f| Sha256Hex::of(f.text.as_bytes()))
        .chain(render_subagent_files(a).map(|(_, text)| Sha256Hex::of(text.as_bytes())))
        .collect();
    hashes.sort();
    hashes
}

/// Returns the bytes of each file that katai puts into the agent `a`, by the
/// file's absolute path. Fails with `PathNotUtf8`, because the manifest, in which
/// an install records what it wrote, keeps the paths as text. Fails with `Io`
/// whose `doing` is `ResolveFolder` where a folder that a file goes into, such as
/// the skills folder or that of the subagents, is a link to nothing.
pub fn build_agent_files(
    a: CodingAgent,
    f: &AgentFolders,
) -> Result<BTreeMap<String, Vec<u8>>, FileError> {
    let skills_folder = a.skills_folder(f);
    let subagents_folder = a.subagents_folder(f);
    let skill_files =
        select_skill_files(a).map(|file| (skills_folder.join(file.path), file.text.to_owned()));
    let subagent_files =
        render_subagent_files(a).map(|(name, text)| (subagents_folder.join(name), text));
    skill_files
        .chain(subagent_files)
        .map(|(path, text)| {
            // The manifest has one path for a file, however its folder was
            // spelled. By a second spelling, a file that katai wrote would look like
            // one of the owner's, and the install would stop at it. A link at the
            // file itself stays in the path, because the install refuses to write
            // over one.
            let path = canonicalize_parent(&path)?;
            Ok((path, text.into_bytes()))
        })
        .collect()
}
