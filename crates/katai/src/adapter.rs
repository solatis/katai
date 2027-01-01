//! The coding agents that katai serves. `CodingAgent` has a case per agent,
//! and its methods hold what differs for each agent. The rest of the program
//! asks them and names no agent (ADR-3). This module also has the types of
//! what differs per agent: the capabilities that a session may have, the ways
//! in which it may wait for its subagents, the folders that the files of an
//! agent lie below, and a subagent before it has the format of an agent.

use std::collections::BTreeSet;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, value};

use crate::agent_settings::{AgentSetting, RequiredAgentSetting};
use crate::files::ResolvedPath;
use crate::word_enum::{UnknownWordError, WordEnum, parse_word};

/// What a coding-agent session can do beyond running a command. katai
/// prints a stage's step as a text made of templates. A template may ask for
/// a capability, and katai prints that template only to a session that has it
/// (ADR-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Capability {
    /// The owner's reply starts the session's next turn by itself.
    WakeOnReply,
    /// The session can be handed over to a fresh one before the next stage.
    Handover,
    /// A command runs beside the work, and its end wakes the session.
    BackgroundCommand,
    /// The session passes a model and an effort when it starts a subagent.
    SubagentModelOverride,
}

/// How a session waits for the subagents that it started.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubagentWaitMethod {
    /// The end of a subagent starts the session's next turn by itself.
    WakeOnEnd,
    /// The end of a subagent starts no turn. The session calls the tool of this
    /// name, which returns once a subagent has ended or its own time limit has
    /// passed.
    Tool(String),
}

/// The folders that the files of an agent lie below.
#[derive(Debug)]
pub struct AgentFolders {
    /// The home folder of the account, or the folder that katai's option `--home`
    /// or the variable `KATAI_HOME` names.
    pub home_folder: PathBuf,
    /// The agent's own folder, as `~/.claude`.
    pub config_folder: PathBuf,
}

/// A subagent of katai, from which its file is written in the form of each agent.
#[derive(Debug)]
pub struct SubagentDefinition {
    /// The name by which a session starts it, as `katai-attacker`.
    pub name: String,
    /// What it does, for the model that chooses a subagent.
    pub description: String,
    /// Whether the instruction files of the repository and of the owner, such as
    /// `AGENTS.md`, stand in its context. An agent that cannot leave them out shows
    /// them to every subagent.
    pub reads_project_instructions: bool,
    pub instructions: String,
}

/// A coding agent that katai serves. The cases stand in the order of their
/// names, so a map with an agent in its key lists the agents by name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum CodingAgent {
    ClaudeCode,
    Codex,
}

impl WordEnum for CodingAgent {
    /// Every agent. A command that finds the variables of several agents
    /// names them in this order.
    const ALL: &'static [Self] = &[Self::ClaudeCode, Self::Codex];

    /// Returns the agent's name in an event, as `claude-code`. It is also the
    /// agent's key below `models` in the owner's settings file, and it names the
    /// agent in `install.json`. Another name would make a file that has this one
    /// fail to read.
    fn word(self) -> &'static str {
        match self {
            Self::ClaudeCode => "claude-code",
            Self::Codex => "codex",
        }
    }
}

impl TryFrom<String> for CodingAgent {
    type Error = UnknownWordError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        parse_word(s, "coding agent")
    }
}

impl From<CodingAgent> for String {
    fn from(a: CodingAgent) -> Self {
        a.word().to_owned()
    }
}

impl CodingAgent {
    /// Returns the variable that holds the session's id in each shell
    /// command of the agent. In a subagent's command it holds the id of the
    /// main session, the one that the owner started and that started the
    /// subagent.
    pub fn session_variable(self) -> &'static str {
        match self {
            Self::ClaudeCode => "CLAUDE_CODE_SESSION_ID",
            // A subagent of Codex has a thread of its own in `CODEX_THREAD_ID`.
            // This variable keeps the main session's id, and katai sends the
            // owner's replies to the main session.
            Self::Codex => "CODEX_SESSION_ID",
        }
    }

    /// Returns what each session of the agent can do with katai as it is
    /// installed now. A capability that rests on a plugin, such as the one that
    /// hands the owner's reply to a session, is left out, because nothing tells
    /// katai yet whether the plugin is there (ADR-3). `Handover` in Claude Code is
    /// listed all the same, for now. A capability that rests on a setting
    /// of the agent, as `SubagentModelOverride` does in Codex, is listed where
    /// the setting is on by default. The owner may have turned it off, so a text
    /// for such a capability says what the session does without it.
    pub fn capabilities(self) -> BTreeSet<Capability> {
        match self {
            Self::ClaudeCode => BTreeSet::from([
                // Temporary: every session is said to have the handover, although it
                // rests on a plugin. The text for it says what a session without the
                // tool does. It ends once katai finds out for each session whether it
                // has the tool (ADR-3).
                Capability::Handover,
                Capability::BackgroundCommand,
                Capability::SubagentModelOverride,
            ]),
            // The end of a background command does not wake a session of Codex, which
            // reads the running command again until it ends (ADR-3).
            Self::Codex => BTreeSet::from([Capability::SubagentModelOverride]),
        }
    }

    /// Returns how a session of the agent waits for its subagents, with the
    /// agent's default settings.
    pub fn subagent_wait_method(self) -> SubagentWaitMethod {
        match self {
            Self::ClaudeCode => SubagentWaitMethod::WakeOnEnd,
            // The feature `wake_on_agent_messages` of Codex would wake the session at
            // the end of a subagent. It is off by default (ADR-3).
            Self::Codex => SubagentWaitMethod::Tool("wait_agent".to_owned()),
        }
    }

    /// Returns the variable by which an owner moves the agent's own folder.
    pub fn config_folder_variable(self) -> &'static str {
        match self {
            Self::ClaudeCode => "CLAUDE_CONFIG_DIR",
            Self::Codex => "CODEX_HOME",
        }
    }

    /// Returns the name of the agent's own folder below the home folder, where no
    /// variable moves it.
    pub fn default_config_folder_name(self) -> &'static str {
        match self {
            Self::ClaudeCode => ".claude",
            Self::Codex => ".codex",
        }
    }

    /// Returns the folder that the agent reads the owner's skills from.
    pub fn skills_folder(self, f: &AgentFolders) -> PathBuf {
        match self {
            Self::ClaudeCode => f.config_folder.join("skills"),
            // Codex reads the owner's skills from `~/.agents/skills`, which no
            // variable moves, and not from its own folder.
            Self::Codex => f.home_folder.join(".agents").join("skills"),
        }
    }

    /// Says whether the agent uses the file `path` of a skill, a path relative to
    /// the skill's folder.
    pub fn reads_skill_file(self, path: &str) -> bool {
        match self {
            // The file holds settings that only Codex reads. What they say stands
            // for Claude Code in `SKILL.md`.
            Self::ClaudeCode => path != "agents/openai.yaml",
            Self::Codex => true,
        }
    }

    /// Returns the folder that the agent reads the owner's subagents from.
    pub fn subagents_folder(self, f: &AgentFolders) -> PathBuf {
        match self {
            Self::ClaudeCode | Self::Codex => f.config_folder.join("agents"),
        }
    }

    /// Writes the subagent `s` in the form of the agent. Returns the name of its
    /// file and the text.
    pub fn render_subagent(self, s: &SubagentDefinition) -> (String, String) {
        match self {
            Self::ClaudeCode => {
                // The front matter is YAML, which reads a string of JSON as it is, so
                // a colon in the description does no harm.
                let quote = |t: &str| serde_json::Value::from(t).to_string();
                let omission = if s.reads_project_instructions {
                    ""
                } else {
                    "omitClaudeMd: true\n"
                };
                // The shell is there because each of katai's subagents hands in its
                // answer by a command. Only its text keeps it from changing a file
                // (ADR-39).
                let text = format!(
                    "---\nname: {}\ndescription: {}\ntools: Read, Grep, Glob, Bash\n{omission}---\n\n{}",
                    quote(&s.name),
                    quote(&s.description),
                    s.instructions
                );
                (format!("{}.md", s.name), text)
            }
            // A subagent of Codex has the tools of the session that starts it. Codex
            // has no key that leaves out the instruction files (ADR-39).
            Self::Codex => {
                let mut d = DocumentMut::new();
                d["name"] = value(&s.name);
                d["description"] = value(&s.description);
                d["developer_instructions"] = value(&s.instructions);
                (format!("{}.toml", s.name), d.to_string())
            }
        }
    }

    /// Returns the path of the file that the agent reads the owner's settings from.
    pub fn settings_file(self, f: &AgentFolders) -> PathBuf {
        match self {
            Self::ClaudeCode => f.config_folder.join("settings.json"),
            Self::Codex => f.config_folder.join("config.toml"),
        }
    }

    /// Says whether the agent's sandbox keeps the git folder of a repository
    /// read-only by default.
    pub fn keeps_git_folder_read_only(self) -> bool {
        match self {
            Self::ClaudeCode => false,
            Self::Codex => true,
        }
    }

    /// Returns what katai needs in the settings of the agent. `standards_folder` is the one
    /// that `find_standards_folder` returns for the agent. `common_git_folder` is that of
    /// the repository around the current folder, where there is one. An agent that does not
    /// keep it read-only needs no setting for it.
    pub fn required_settings(
        self,
        data_folder: &ResolvedPath,
        standards_folder: &str,
        common_git_folder: Option<&ResolvedPath>,
    ) -> Vec<RequiredAgentSetting> {
        let data_folder = data_folder.as_str().to_owned();
        match self {
            Self::ClaudeCode => vec![
                RequiredAgentSetting {
                    reason: "Lets Claude Code run the commands of katai without a question."
                        .to_owned(),
                    setting: AgentSetting::JsonListEntry {
                        section: "permissions".to_owned(),
                        list: "allow".to_owned(),
                        entry: "Bash(katai:*)".to_owned(),
                    },
                    needs_consent: false,
                },
                RequiredAgentSetting {
                    reason: "Lets Claude Code read and write katai's files of each unit and its \
                             worktrees, which lie outside your repositories."
                        .to_owned(),
                    setting: AgentSetting::JsonListEntry {
                        section: "permissions".to_owned(),
                        list: "additionalDirectories".to_owned(),
                        entry: data_folder,
                    },
                    needs_consent: true,
                },
                // The task of a check names the rule files by their paths. Without this
                // setting Claude Code asks the owner before its first read of one, and
                // refuses the read where nobody can answer.
                RequiredAgentSetting {
                    reason: "Lets Claude Code read the standards of katai, which lie outside your \
                             repositories."
                        .to_owned(),
                    setting: AgentSetting::JsonListEntry {
                        section: "permissions".to_owned(),
                        list: "additionalDirectories".to_owned(),
                        entry: standards_folder.to_owned(),
                    },
                    needs_consent: true,
                },
            ],
            // The sandbox of Codex lets a session read every file, so the standards need no
            // setting there.
            Self::Codex => {
                let writable_root = |entry| AgentSetting::TomlListEntry {
                    section: "sandbox_workspace_write".to_owned(),
                    list: "writable_roots".to_owned(),
                    entry,
                };
                let mut settings = vec![
                    // The sandbox writes only below the folder of the session and the
                    // roots listed here. The data folder holds the worktrees and the
                    // units' folders.
                    RequiredAgentSetting {
                        reason: "Lets Codex write katai's files of each unit and its worktrees, \
                                 which lie outside your repositories."
                            .to_owned(),
                        setting: writable_root(data_folder),
                        needs_consent: true,
                    },
                    RequiredAgentSetting {
                        reason: "Lets the commands of katai reach its server and GitHub from the \
                                 sandbox of Codex. Every other command there gets the network too."
                            .to_owned(),
                        setting: AgentSetting::TomlSwitch {
                            section: "sandbox_workspace_write".to_owned(),
                            key: "network_access".to_owned(),
                            default: false,
                        },
                        needs_consent: true,
                    },
                    // Without the feature the start of a subagent takes no model. It is
                    // on by default, so only an owner who turned it off misses it.
                    RequiredAgentSetting {
                        reason: "Lets katai choose the model of each subagent that Codex starts."
                            .to_owned(),
                        setting: AgentSetting::TomlSwitch {
                            section: "features".to_owned(),
                            key: "multi_agent_v2".to_owned(),
                            default: true,
                        },
                        needs_consent: true,
                    },
                ];
                // The sandbox keeps the git folder read-only also in the repository
                // that a session starts in, so a commit fails without this root. The
                // owner runs the install once in each repository, and each run adds
                // the git folder of that repository (ADR-12).
                settings.extend(common_git_folder.map(|g| RequiredAgentSetting {
                    reason: format!(
                        "Lets Codex commit in the repository whose git folder is {}. Every \
                         session of Codex can then change that folder, also its hooks, which run \
                         outside the sandbox when you use git yourself.",
                        g.as_str()
                    ),
                    setting: writable_root(g.as_str().to_owned()),
                    needs_consent: true,
                }));
                settings
            }
        }
    }
}
