use super::*;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use toml_edit::DocumentMut;

use crate::files::collect_file_paths;

#[test]
fn the_binary_holds_every_file_of_the_skills_and_subagents_and_both_gates_agree_and_a_subagent_arrives_whole_in_each_agent()
 {
    let skills = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skills");
    let mut on_disk = Vec::new();
    collect_file_paths(&skills, "", &mut on_disk).unwrap();
    // A file directly in `skills/`, such as its README, and the index of the
    // subagents are for whoever changes a text and are not installed.
    let installed: BTreeSet<&str> = on_disk
        .iter()
        .map(String::as_str)
        .filter(|p| p.contains('/') && *p != "subagents/AGENTS.md")
        .collect();
    let embedded: BTreeMap<&str, &str> = SKILL_FILES
        .iter()
        .chain(SUBAGENT_FILES)
        .map(|f| (f.path, f.text))
        .collect();
    assert_eq!(embedded.keys().copied().collect::<BTreeSet<_>>(), installed);
    for (path, text) in &embedded {
        assert_eq!(
            fs::read_to_string(skills.join(path)).unwrap(),
            *text,
            "{path}"
        );
    }

    // A skill that only the owner opens, by typing its name, has a gate for each
    // agent: a line that keeps the model from opening the skill, in a file that the
    // agent reads. With one gate alone, the model of the other agent could open it.
    let has_line = |path: &str, line: &str| {
        embedded
            .get(path)
            .is_some_and(|text| text.lines().any(|l| l.trim() == line))
    };
    let skill_names: BTreeSet<&str> = embedded
        .keys()
        .filter_map(|p| p.strip_suffix("/SKILL.md"))
        .collect();
    let closed_in = |file: &str, line: &str| -> BTreeSet<&str> {
        skill_names
            .iter()
            .copied()
            .filter(|name| has_line(&format!("{name}/{file}"), line))
            .collect()
    };
    let closed_in_skill_file = closed_in("SKILL.md", "disable-model-invocation: true");
    let closed_in_codex_file = closed_in("agents/openai.yaml", "allow_implicit_invocation: false");
    // The skills are named here, because two misspelled keys would otherwise pass
    // as a skill that the model may open.
    let typed_skills = BTreeSet::from(["katai-setup", "katai-start"]);
    assert_eq!(closed_in_skill_file, typed_skills);
    assert_eq!(closed_in_codex_file, typed_skills);

    // The file of a subagent has a format of its own in each agent. In both, its
    // name, its description and its instructions arrive as the source has them.
    for f in SUBAGENT_FILES {
        let s = parse_subagent_definition(f);
        let is_cold_reader = s.name == "katai-cold-reader";
        assert_eq!(s.reads_project_instructions, !is_cold_reader, "{}", f.path);
        let (_file_name, in_claude_code) = CodingAgent::ClaudeCode.render_subagent(&s);
        let (front_matter, below) = in_claude_code
            .strip_prefix("---\n")
            .and_then(|t| t.split_once("\n---\n\n"))
            .unwrap();
        assert_eq!(below, s.instructions, "{}", f.path);
        let y = parse_strict_yaml(front_matter).unwrap();
        let keys = y.document().unwrap().as_mapping().unwrap();
        let mut expected = vec![
            ("name", s.name.as_str()),
            ("description", &s.description),
            // These are the tools that a subagent needs to read and to hand in its
            // answer.
            ("tools", "Read, Grep, Glob, Bash"),
        ];
        // The key keeps the instruction files of the project from the subagent.
        if is_cold_reader {
            expected.push(("omitClaudeMd", "true"));
        }
        assert_eq!(keys.len(), expected.len(), "{front_matter}");
        for (key, expected) in expected {
            let v = keys.get(key).unwrap();
            assert_eq!(v.as_scalar().unwrap().as_string(), expected, "{key}");
        }
        // In Codex a subagent has the tools of the session, and nothing keeps the
        // instruction files from it, so the file has three keys.
        let (_file_name, in_codex) = CodingAgent::Codex.render_subagent(&s);
        let d: DocumentMut = in_codex.parse().unwrap();
        assert_eq!(d.len(), 3, "{in_codex}");
        for (key, expected) in [
            ("name", &s.name),
            ("description", &s.description),
            ("developer_instructions", &s.instructions),
        ] {
            assert_eq!(d[key].as_str(), Some(expected.as_str()), "{key}");
        }
    }
}
