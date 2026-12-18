use crate::model::{DocumentPayload, Section};

const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;
const TITLE_BOOST: f64 = 2.0;
const SNIPPET_WORD_RADIUS: usize = 14;
const SNIPPET_MAX_WORDS: usize = 36;

pub struct SearchHit<'a> {
    pub document: &'a DocumentPayload,
    pub section: &'a Section,
    pub score: f64,
    pub snippet: String,
}

pub fn search_sections<'a>(
    documents: &'a [DocumentPayload],
    query: &str,
    language: Option<&str>,
    guideline_type: Option<&str>,
    limit: usize,
) -> Vec<SearchHit<'a>> {
    let query_terms = tokenize(query);
    if query_terms.is_empty() || limit == 0 {
        return Vec::new();
    }

    let sections = documents
        .iter()
        .filter(|document| document.metadata.status == "active")
        .filter(|document| {
            guideline_type.is_none_or(|kind| document.metadata.kind.as_str() == kind)
        })
        .filter(|document| {
            language.is_none_or(|requested| {
                document
                    .metadata
                    .languages
                    .iter()
                    .any(|value| value == "all" || value.eq_ignore_ascii_case(requested))
            })
        })
        .flat_map(|document| {
            document
                .sections
                .iter()
                .map(move |section| (document, section))
        })
        .collect::<Vec<_>>();
    if sections.is_empty() {
        return Vec::new();
    }

    let average_length = sections
        .iter()
        .map(|(_, section)| tokenize(&section.text).len() as f64)
        .sum::<f64>()
        / sections.len() as f64;
    let average_length = average_length.max(1.0);
    let mut hits = Vec::new();

    for (document, section) in sections.iter().copied() {
        let tokens = tokenize(&section.text);
        let title_tokens = tokenize(&section.title);
        let document_length = tokens.len() as f64;
        let mut score = 0.0;

        for term in &query_terms {
            let term_frequency = tokens.iter().filter(|token| *token == term).count() as f64;
            let title_frequency = title_tokens.iter().filter(|token| *token == term).count() as f64;
            if term_frequency == 0.0 && title_frequency == 0.0 {
                continue;
            }

            let document_frequency = sections
                .iter()
                .filter(|(_, candidate)| {
                    tokenize(&candidate.text).iter().any(|token| token == term)
                })
                .count() as f64;
            let inverse_document_frequency = ((sections.len() as f64 - document_frequency + 0.5)
                / (document_frequency + 0.5)
                + 1.0)
                .ln();
            let denominator = term_frequency
                + BM25_K1 * (1.0 - BM25_B + BM25_B * document_length / average_length);
            if term_frequency > 0.0 {
                score +=
                    inverse_document_frequency * term_frequency * (BM25_K1 + 1.0) / denominator;
            }
            score += title_frequency * TITLE_BOOST;
        }

        if score > 0.0 {
            hits.push(SearchHit {
                document,
                section,
                score,
                snippet: make_snippet(&section.text, &query_terms),
            });
        }
    }

    hits.sort_by(|left, right| {
        right
            .score
            .total_cmp(&left.score)
            .then_with(|| left.document.metadata.id.cmp(&right.document.metadata.id))
            .then_with(|| left.section.id.cmp(&right.section.id))
    });
    hits.truncate(limit);
    hits
}

fn tokenize(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    for character in value.chars().flat_map(char::to_lowercase) {
        if character.is_alphanumeric() {
            token.push(character);
        } else if !token.is_empty() {
            tokens.push(std::mem::take(&mut token));
        }
    }
    if !token.is_empty() {
        tokens.push(token);
    }
    tokens
}

fn make_snippet(text: &str, query_terms: &[String]) -> String {
    let words = text.split_whitespace().collect::<Vec<_>>();
    if words.len() <= SNIPPET_MAX_WORDS {
        return words.join(" ");
    }

    let match_index = words
        .iter()
        .position(|word| {
            let normalized = tokenize(word);
            normalized.iter().any(|value| query_terms.contains(value))
        })
        .unwrap_or(0);
    let start = match_index.saturating_sub(SNIPPET_WORD_RADIUS);
    let end = (start + SNIPPET_MAX_WORDS).min(words.len());
    let prefix = if start > 0 { "... " } else { "" };
    let suffix = if end < words.len() { " ..." } else { "" };
    format!("{prefix}{}{suffix}", words[start..end].join(" "))
}

#[cfg(test)]
mod tests {
    use crate::model::{DocumentPayload, FrontMatter, GuidelineType, Section, TemplateType};

    use super::search_sections;

    fn document(id: &str, kind: GuidelineType, language: &str, text: &str) -> DocumentPayload {
        DocumentPayload {
            metadata: FrontMatter {
                id: id.to_owned(),
                title: id.to_owned(),
                summary: "A test document.".to_owned(),
                kind,
                languages: vec![language.to_owned()],
                use_cases: vec!["all".to_owned()],
                products: vec!["all".to_owned()],
                status: "active".to_owned(),
                template: None::<TemplateType>,
                name: None,
                description: None,
            },
            markdown: text.to_owned(),
            sections: vec![Section {
                id: "secrets".to_owned(),
                title: "Protect secrets".to_owned(),
                path: vec!["Protect secrets".to_owned()],
                markdown: text.to_owned(),
                text: text.to_owned(),
            }],
        }
    }

    #[test]
    fn ranks_matches_and_applies_type_and_language_filters() {
        let documents = vec![
            document(
                "security-guide",
                GuidelineType::Security,
                "javascript",
                "Never commit secrets or API keys.",
            ),
            document(
                "javascript-guide",
                GuidelineType::Standard,
                "javascript",
                "Prefer named constants.",
            ),
        ];
        let hits = search_sections(&documents, "secrets", None, Some("security"), 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].document.metadata.id, "security-guide");
        assert!(hits[0].snippet.contains("secrets"));
        assert!(search_sections(&documents, "secrets", Some("rust"), None, 5).is_empty());
    }
}
