use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum GuidelineType {
    Standard,
    Security,
    Process,
    Testing,
    Template,
    Context,
}

impl GuidelineType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Security => "security",
            Self::Process => "process",
            Self::Testing => "testing",
            Self::Template => "template",
            Self::Context => "context",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "standard" => Some(Self::Standard),
            "security" => Some(Self::Security),
            "process" => Some(Self::Process),
            "testing" => Some(Self::Testing),
            "template" => Some(Self::Template),
            "context" => Some(Self::Context),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum TemplateType {
    JiraBug,
    JiraEpic,
    JiraStory,
    JiraTask,
    Readme,
    PullRequest,
}

impl TemplateType {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::JiraBug => "jira-bug",
            Self::JiraEpic => "jira-epic",
            Self::JiraStory => "jira-story",
            Self::JiraTask => "jira-task",
            Self::Readme => "readme",
            Self::PullRequest => "pull-request",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "jira-bug" => Some(Self::JiraBug),
            "jira-epic" => Some(Self::JiraEpic),
            "jira-story" => Some(Self::JiraStory),
            "jira-task" => Some(Self::JiraTask),
            "readme" => Some(Self::Readme),
            "pull-request" => Some(Self::PullRequest),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FrontMatter {
    pub id: String,
    pub title: String,
    pub summary: String,
    #[serde(rename = "type")]
    pub kind: GuidelineType,
    pub languages: Vec<String>,
    pub use_cases: Vec<String>,
    pub products: Vec<String>,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<TemplateType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl FrontMatter {
    pub fn validate(&self) -> Result<(), String> {
        if !is_kebab_id(&self.id) {
            return Err(format!("id must be lowercase kebab-case: {}", self.id));
        }
        if self.title.trim().is_empty() {
            return Err("title must not be empty".to_owned());
        }
        if self.summary.trim().is_empty()
            || self.summary.contains(['\n', '\r'])
            || !self.summary.trim_end().ends_with(['.', '!', '?'])
        {
            return Err("summary must be one sentence ending with punctuation".to_owned());
        }
        for (field, values) in [
            ("languages", &self.languages),
            ("use_cases", &self.use_cases),
            ("products", &self.products),
        ] {
            if values.is_empty() || values.iter().any(|value| value.trim().is_empty()) {
                return Err(format!(
                    "{field} must be a non-empty list of non-empty strings"
                ));
            }
        }
        if !matches!(self.status.as_str(), "active" | "draft" | "deprecated") {
            return Err(format!(
                "status must be active, draft, or deprecated: {}",
                self.status
            ));
        }
        if self.kind == GuidelineType::Template && self.template.is_none() {
            return Err("template documents require a template value".to_owned());
        }
        if self.kind != GuidelineType::Template && self.template.is_some() {
            return Err("template is only valid when type is template".to_owned());
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DocumentMetadata {
    pub id: String,
    pub title: String,
    pub summary: String,
    #[serde(rename = "type")]
    pub kind: GuidelineType,
    pub languages: Vec<String>,
    pub use_cases: Vec<String>,
    pub products: Vec<String>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub template: Option<TemplateType>,
    pub sections: Vec<SectionMetadata>,
}

impl From<(&FrontMatter, Vec<SectionMetadata>)> for DocumentMetadata {
    fn from((metadata, sections): (&FrontMatter, Vec<SectionMetadata>)) -> Self {
        Self {
            id: metadata.id.clone(),
            title: metadata.title.clone(),
            summary: metadata.summary.clone(),
            kind: metadata.kind.clone(),
            languages: metadata.languages.clone(),
            use_cases: metadata.use_cases.clone(),
            products: metadata.products.clone(),
            status: metadata.status.clone(),
            template: metadata.template.clone(),
            sections,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct SectionMetadata {
    pub id: String,
    pub title: String,
    pub path: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub path: Vec<String>,
    pub markdown: String,
    pub text: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct DocumentPayload {
    pub metadata: FrontMatter,
    pub markdown: String,
    pub sections: Vec<Section>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GuidelineIndex {
    pub content_version: String,
    pub documents: Vec<DocumentMetadata>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GuidelineBundle {
    pub content_version: String,
    pub documents: Vec<DocumentPayload>,
}

impl DocumentPayload {
    pub fn section_metadata(&self) -> Vec<SectionMetadata> {
        self.sections
            .iter()
            .map(|section| SectionMetadata {
                id: section.id.clone(),
                title: section.title.clone(),
                path: section.path.clone(),
            })
            .collect()
    }

    pub fn index_metadata(&self) -> DocumentMetadata {
        DocumentMetadata::from((&self.metadata, self.section_metadata()))
    }
}

fn is_kebab_id(value: &str) -> bool {
    let mut previous_was_hyphen = true;
    for character in value.chars() {
        match character {
            'a'..='z' | '0'..='9' => previous_was_hyphen = false,
            '-' if !previous_was_hyphen => previous_was_hyphen = true,
            _ => return false,
        }
    }
    !previous_was_hyphen
}

#[cfg(test)]
mod tests {
    use super::{FrontMatter, GuidelineType, TemplateType};

    fn valid_metadata() -> FrontMatter {
        FrontMatter {
            id: "sample-guideline".to_owned(),
            title: "Sample guideline".to_owned(),
            summary: "Use this guideline for the sample case.".to_owned(),
            kind: GuidelineType::Standard,
            languages: vec!["all".to_owned()],
            use_cases: vec!["all".to_owned()],
            products: vec!["all".to_owned()],
            status: "active".to_owned(),
            template: None,
            name: None,
            description: None,
        }
    }

    #[test]
    fn validates_metadata_and_existing_skill_fields() {
        let parsed: FrontMatter = serde_yaml_ng::from_str(
            "name: pon-coding-standards\ndescription: Existing skill metadata\nid: pon-coding-standards\ntitle: Pon coding standards\nsummary: Apply Pon coding standards.\ntype: standard\nlanguages: [all]\nuse_cases: [all]\nproducts: [all]\nstatus: active\n",
        )
        .expect("skill metadata parses");
        parsed.validate().expect("metadata is valid");
    }

    #[test]
    fn rejects_invalid_ids_and_templates() {
        let mut metadata = valid_metadata();
        metadata.id = "Not valid".to_owned();
        assert!(metadata.validate().is_err());

        let mut metadata = valid_metadata();
        metadata.kind = GuidelineType::Template;
        assert!(metadata.validate().is_err());

        metadata.template = Some(TemplateType::JiraStory);
        assert!(metadata.validate().is_ok());
    }

    #[test]
    fn rejects_empty_filters_and_invalid_status() {
        let mut metadata = valid_metadata();
        metadata.languages.clear();
        assert!(metadata.validate().is_err());

        let mut metadata = valid_metadata();
        metadata.status = "retired".to_owned();
        assert!(metadata.validate().is_err());
    }
}
