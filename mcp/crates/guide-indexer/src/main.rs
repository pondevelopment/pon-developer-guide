use std::{
    collections::{BTreeMap, HashSet},
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use guide_core::{
    model::{DocumentPayload, GuidelineBundle, GuidelineIndex},
    parse::parse_document,
};
use serde::Deserialize;

const SONAR_XML_PATH: &str = "tools/sonarcloud/sonarcloud_quality_profile_javascript.xml";
const SONAR_MARKDOWN_PATH: &str = "tools/sonarcloud/sonarcloud_quality_profile_javascript.md";
const OUTPUT_DIRECTORY: &str = "mcp/dist";
const CONTENT_VERSION_ENV: &str = "CONTENT_VERSION";

fn main() {
    if let Err(error) = run_cli() {
        eprintln!("indexer error: {error}");
        std::process::exit(1);
    }
}

fn run_cli() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let command = args.next().unwrap_or_else(|| "build".to_owned());
    let check = args.any(|argument| argument == "--check");
    let root = repository_root()?;
    match command.as_str() {
        "build" => build(&root),
        "validate" => {
            let documents = load_documents(&root)?;
            println!("Validated {} guidelines.", documents.len());
            Ok(())
        }
        "sonar" => update_sonar_summary(&root, check),
        _ => Err(format!(
            "unknown command {command}; use build, validate, or sonar"
        )),
    }
}

fn repository_root() -> Result<PathBuf, String> {
    let current = env::current_dir().map_err(|error| error.to_string())?;
    for candidate in current.ancestors() {
        if candidate.join("tools/sonarcloud").is_dir() && candidate.join("README.md").is_file() {
            return Ok(candidate.to_path_buf());
        }
    }
    Err("could not find repository root (expected README.md and tools/sonarcloud/)".to_owned())
}

fn build(root: &Path) -> Result<(), String> {
    update_sonar_summary(root, false)?;
    let documents = load_documents(root)?;
    let content_version = content_version(root);
    let index = GuidelineIndex {
        content_version: content_version.clone(),
        documents: documents
            .iter()
            .map(DocumentPayload::index_metadata)
            .collect(),
    };
    let bundle = GuidelineBundle {
        content_version,
        documents,
    };
    let output_directory = root.join(OUTPUT_DIRECTORY);
    let docs_directory = output_directory.join("docs");
    fs::create_dir_all(&docs_directory).map_err(|error| error.to_string())?;
    for document in &bundle.documents {
        write_json(
            &docs_directory.join(format!("{}.json", document.metadata.id)),
            document,
        )?;
    }
    write_json(&output_directory.join("index.json"), &index)?;
    write_json(&output_directory.join("bundle.json"), &bundle)?;
    println!(
        "Indexed {} documents at content version {}.",
        bundle.documents.len(),
        bundle.content_version
    );
    Ok(())
}

fn write_json(path: &Path, value: &impl serde::Serialize) -> Result<(), String> {
    let content = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    fs::write(path, format!("{content}\n")).map_err(|error| error.to_string())
}

fn load_documents(root: &Path) -> Result<Vec<DocumentPayload>, String> {
    let mut files = Vec::new();
    collect_markdown(root, root, &mut files)?;
    files.sort();

    let mut documents = Vec::new();
    let mut ids = HashSet::new();
    let mut skipped = Vec::new();
    for relative_path in files {
        let content = fs::read_to_string(root.join(&relative_path))
            .map_err(|error| format!("{}: {error}", relative_path.display()))?;
        if !has_front_matter(&content) {
            skipped.push(relative_path.display().to_string());
            continue;
        }
        let document = parse_document(&content)
            .map_err(|error| format!("{}: {error}", relative_path.display()))?;
        if !ids.insert(document.metadata.id.clone()) {
            return Err(format!(
                "{}: duplicate document id {}",
                relative_path.display(),
                document.metadata.id
            ));
        }
        documents.push(document);
    }

    if !skipped.is_empty() {
        eprintln!(
            "warning: skipped Markdown without front matter: {}",
            skipped.join(", ")
        );
    }
    documents.sort_by(|left, right| left.metadata.id.cmp(&right.metadata.id));
    Ok(documents)
}

fn collect_markdown(root: &Path, directory: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let entries =
        fs::read_dir(directory).map_err(|error| format!("{}: {error}", directory.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let path = entry.path();
        let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
        if path.is_dir() {
            if should_exclude_directory(relative) {
                continue;
            }
            collect_markdown(root, &path, files)?;
        } else if path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
            && !should_exclude_file(relative)
        {
            files.push(relative.to_path_buf());
        }
    }
    Ok(())
}

fn should_exclude_directory(relative: &Path) -> bool {
    let path = relative.to_string_lossy().replace('\\', "/");
    path == ".git"
        || path.starts_with(".git/")
        || path == "mcp"
        || path.starts_with("mcp/")
        || path == "target"
        || path.starts_with("target/")
        || path == "dist"
        || path.starts_with("dist/")
        || path == "node_modules"
        || path.starts_with("node_modules/")
        || path == ".github/agents"
        || path.starts_with(".github/agents/")
}

fn should_exclude_file(relative: &Path) -> bool {
    matches!(
        relative.to_string_lossy().replace('\\', "/").as_str(),
        "picking-llms-in-copilot.md" | "templates/jira/README.md" | "CONTRIBUTING.md"
    )
}

fn has_front_matter(content: &str) -> bool {
    content.starts_with("---\n")
        || content.starts_with("---\r\n")
        || content.starts_with("\u{feff}---\n")
        || content.starts_with("\u{feff}---\r\n")
}

fn update_sonar_summary(root: &Path, check: bool) -> Result<(), String> {
    let xml_path = root.join(SONAR_XML_PATH);
    let markdown_path = root.join(SONAR_MARKDOWN_PATH);
    let xml = fs::read_to_string(&xml_path)
        .map_err(|error| format!("{}: {error}", xml_path.display()))?;
    let generated = render_sonar_summary(&xml)?;
    if check {
        let existing = fs::read_to_string(&markdown_path)
            .map_err(|error| format!("{}: {error}", markdown_path.display()))?;
        if existing != generated {
            return Err(format!(
                "{} is out of date; run `cargo run --manifest-path mcp/Cargo.toml -p guide-indexer -- sonar`",
                markdown_path.display()
            ));
        }
        println!("SonarCloud Markdown summary is up to date.");
    } else {
        fs::write(&markdown_path, generated)
            .map_err(|error| format!("{}: {error}", markdown_path.display()))?;
        println!("Generated {}", markdown_path.display());
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct SonarProfile {
    name: String,
    language: String,
    rules: SonarRules,
}

#[derive(Debug, Deserialize)]
struct SonarRules {
    #[serde(default)]
    rule: Vec<SonarRule>,
}

#[derive(Debug, Deserialize)]
struct SonarRule {
    key: String,
    priority: String,
    #[serde(default)]
    parameters: SonarParameters,
}

#[derive(Debug, Default, Deserialize)]
struct SonarParameters {
    #[serde(default)]
    parameter: Vec<SonarParameter>,
}

#[derive(Debug, Deserialize)]
struct SonarParameter {
    key: String,
    value: String,
}

fn render_sonar_summary(xml: &str) -> Result<String, String> {
    let profile: SonarProfile =
        quick_xml::de::from_str(xml).map_err(|error| format!("invalid SonarCloud XML: {error}"))?;
    if profile.rules.rule.is_empty() {
        return Err("SonarCloud profile contains no rules".to_owned());
    }
    let mut counts = BTreeMap::new();
    for rule in &profile.rules.rule {
        *counts.entry(rule.priority.as_str()).or_insert(0_usize) += 1;
    }
    let total = profile.rules.rule.len();
    let mut output = format!(
        "---\nid: sonarcloud-javascript-profile\ntitle: SonarCloud JavaScript quality profile\nsummary: Review this summary of the Pon JavaScript SonarCloud profile, especially its highest-severity and configured rules.\ntype: standard\nlanguages: [javascript]\nuse_cases: [code-quality]\nproducts: [all]\nstatus: active\n---\n\n# Pon JavaScript SonarCloud quality profile\n\nThis generated summary is derived from the `{}` profile in `sonarcloud_quality_profile_javascript.xml`. The source contains rule keys and priorities but does not include human-readable rule titles.\n\nTotal rules: **{total}**.\n\n## Rules by priority\n\n| Priority | Count |\n| --- | ---: |\n",
        profile.name
    );
    for (priority, count) in &counts {
        output.push_str(&format!("| {priority} | {count} |\n"));
    }
    output.push_str("\n## Blocker and critical rules\n\n");
    append_rule_group(
        &mut output,
        profile
            .rules
            .rule
            .iter()
            .filter(|rule| matches!(rule.priority.as_str(), "BLOCKER" | "CRITICAL")),
    );
    output.push_str("\n## Rules with custom parameters\n\n");
    append_rule_group(
        &mut output,
        profile
            .rules
            .rule
            .iter()
            .filter(|rule| !rule.parameters.parameter.is_empty()),
    );
    output.push_str(&format!("\nProfile language: `{}`.\n", profile.language));
    Ok(output)
}

fn append_rule_group<'a>(output: &mut String, rules: impl Iterator<Item = &'a SonarRule>) {
    for rule in rules {
        output.push_str(&format!("- **{}** ({})", rule.key, rule.priority));
        if !rule.parameters.parameter.is_empty() {
            let parameters = rule
                .parameters
                .parameter
                .iter()
                .map(|parameter| format!("`{}={}`", parameter.key, parameter.value))
                .collect::<Vec<_>>()
                .join(", ");
            output.push_str(&format!(" — {parameters}"));
        }
        output.push('\n');
    }
}

fn content_version(root: &Path) -> String {
    if let Ok(version) = env::var(CONTENT_VERSION_ENV)
        && !version.trim().is_empty()
    {
        return version;
    }
    let dirty = Command::new("git")
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
        .ok()
        .is_some_and(|output| !output.stdout.is_empty());
    let commit = Command::new("git")
        .args(["rev-parse", "--short=12", "HEAD"])
        .current_dir(root)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|value| !value.is_empty());
    match commit {
        Some(commit) if dirty => format!("{commit}-dirty"),
        Some(commit) => commit,
        None => format!("build-{}", unix_timestamp()),
    }
}

fn unix_timestamp() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{render_sonar_summary, should_exclude_file};
    use std::path::Path;

    #[test]
    fn summary_counts_severities_and_lists_configured_rules() {
        let xml = "<profile><name>Test Profile</name><language>js</language><rules><rule><key>S1</key><priority>BLOCKER</priority><parameters><parameter><key>max</key><value>4</value></parameter></parameters></rule><rule><key>S2</key><priority>MAJOR</priority><parameters/></rule></rules></profile>";
        let markdown = render_sonar_summary(xml).expect("profile parses");
        assert!(markdown.contains("| BLOCKER | 1 |"));
        assert!(markdown.contains("| MAJOR | 1 |"));
        assert!(markdown.contains("**S1** (BLOCKER)"));
        assert!(markdown.contains("`max=4`"));
    }

    #[test]
    fn excludes_only_requested_markdown_paths() {
        assert!(should_exclude_file(Path::new("picking-llms-in-copilot.md")));
        assert!(should_exclude_file(Path::new("templates/jira/README.md")));
        assert!(!should_exclude_file(Path::new("new-guideline.md")));
    }
}
