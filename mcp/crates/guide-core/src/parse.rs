use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::HashMap;

use crate::model::{DocumentPayload, FrontMatter, GuidelineType, Section};

pub fn parse_document(content: &str) -> Result<DocumentPayload, String> {
    let (front_matter, markdown) = split_front_matter(content)?;
    let metadata: FrontMatter =
        serde_yaml_ng::from_str(front_matter).map_err(|error| error.to_string())?;
    metadata.validate()?;
    let sections = split_sections(markdown, &metadata)?;
    Ok(DocumentPayload {
        metadata,
        markdown: markdown.to_owned(),
        sections,
    })
}

pub fn split_front_matter(content: &str) -> Result<(&str, &str), String> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let content = content
        .strip_prefix("---\r\n")
        .or_else(|| content.strip_prefix("---\n"))
        .ok_or_else(|| "document must begin with YAML front matter".to_owned())?;
    if let Some(position) = content.find("\r\n---\r\n") {
        Ok((&content[..position], &content[position + 7..]))
    } else if let Some(position) = content.find("\n---\n") {
        Ok((&content[..position], &content[position + 5..]))
    } else {
        Err("front matter must end with a closing --- line".to_owned())
    }
}

pub fn split_sections(markdown: &str, metadata: &FrontMatter) -> Result<Vec<Section>, String> {
    if metadata.kind == GuidelineType::Context {
        let virtual_sections = split_xmlish_sections(markdown);
        if !virtual_sections.is_empty() {
            return Ok(virtual_sections);
        }
    }
    Ok(split_markdown_sections(markdown))
}

fn split_markdown_sections(markdown: &str) -> Vec<Section> {
    let mut headings = Vec::new();
    let mut current: Option<(usize, u8, String)> = None;
    let parser = Parser::new_ext(markdown, Options::all()).into_offset_iter();
    for (event, range) in parser {
        match event {
            Event::Start(Tag::Heading { level, .. }) => {
                current = Some((range.start, heading_level(level), String::new()));
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some((start, level, title)) = current.take() {
                    headings.push((start, range.end, level, title.trim().to_owned()));
                }
            }
            Event::Text(text) | Event::Code(text) => {
                if let Some((_, _, title)) = current.as_mut() {
                    title.push_str(&text);
                }
            }
            Event::SoftBreak | Event::HardBreak => {
                if let Some((_, _, title)) = current.as_mut() {
                    title.push(' ');
                }
            }
            _ => {}
        }
    }

    if headings.is_empty() {
        return vec![make_section(
            "overview",
            "Overview",
            Vec::new(),
            markdown.to_owned(),
        )];
    }

    let mut sections = Vec::new();
    let mut ids = HashMap::new();
    let mut hierarchy: Vec<(u8, String)> = Vec::new();
    if !markdown[..headings[0].0].trim().is_empty() {
        sections.push(make_section(
            "introduction",
            "Introduction",
            Vec::new(),
            markdown[..headings[0].0].to_owned(),
        ));
    }

    for (index, (start, _, level, title)) in headings.iter().enumerate() {
        while hierarchy
            .last()
            .is_some_and(|(previous_level, _)| previous_level >= level)
        {
            hierarchy.pop();
        }
        hierarchy.push((*level, title.clone()));
        let end = headings
            .get(index + 1)
            .map_or(markdown.len(), |next| next.0);
        let slug = unique_slug(&slugify(title), &mut ids);
        sections.push(make_section(
            &slug,
            title,
            hierarchy.iter().map(|(_, title)| title.clone()).collect(),
            markdown[*start..end].to_owned(),
        ));
    }
    sections
}

fn split_xmlish_sections(markdown: &str) -> Vec<Section> {
    let mut code_fence: Option<(char, usize)> = None;
    let mut ids = HashMap::new();
    let mut offset = 0;
    let mut tag_lines = Vec::new();

    for line in markdown.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if let Some((fence_char, fence_len)) = code_fence {
            if is_closing_fence(trimmed, fence_char, fence_len) {
                code_fence = None;
            }
            offset += line.len();
            continue;
        }
        if let Some((fence_char, fence_len)) = opening_fence(trimmed) {
            code_fence = Some((fence_char, fence_len));
            offset += line.len();
            continue;
        }

        tag_lines.push((
            offset,
            offset + line.len(),
            line.to_owned(),
            scan_tags(line),
        ));
        offset += line.len();
    }

    let mut blocks = Vec::new();
    for (line_index, (start, _, line, tags)) in tag_lines.iter().enumerate() {
        if !line.starts_with('<') {
            continue;
        }
        let Some(opening) = tags.first() else {
            continue;
        };
        if opening.closing || opening.self_closing {
            continue;
        }
        let first_tag_end = line.find('>').unwrap_or(line.len());
        if !line[first_tag_end + 1..].trim().is_empty() {
            continue;
        }
        let mut same_name_depth = 1_usize;
        let mut block_end = None;
        for (_, candidate_end, _, candidate_tags) in tag_lines.iter().skip(line_index + 1) {
            for candidate in candidate_tags.iter().filter(|tag| tag.name == opening.name) {
                if candidate.closing {
                    same_name_depth = same_name_depth.saturating_sub(1);
                    if same_name_depth == 0 {
                        block_end = Some(*candidate_end);
                        break;
                    }
                } else if !candidate.self_closing {
                    same_name_depth += 1;
                }
            }
            if block_end.is_some() {
                break;
            }
        }
        if let Some(block_end) = block_end {
            blocks.push((*start, block_end, opening.name.clone()));
        }
    }

    blocks.sort_by_key(|(start, _, _)| *start);
    let mut selected = Vec::new();
    let mut previous_end = 0;
    for block in blocks {
        if block.0 >= previous_end {
            previous_end = block.1;
            selected.push(block);
        }
    }

    let mut sections = Vec::new();
    let mut previous_end = 0;
    for (index, (start, end, name)) in selected.iter().enumerate() {
        let gap = &markdown[previous_end..*start];
        if !gap.trim().is_empty() {
            let title = if index == 0 {
                "Introduction".to_owned()
            } else {
                format!("Additional context {index}")
            };
            let section_id = unique_slug(&slugify(&title), &mut ids);
            sections.push(make_section(
                &section_id,
                &title,
                vec![title.clone()],
                gap.to_owned(),
            ));
        }
        let title = title_from_tag(name);
        let section_id = unique_slug(&slugify(name), &mut ids);
        sections.push(make_section(
            &section_id,
            &title,
            vec![title.clone()],
            markdown[*start..*end].to_owned(),
        ));
        previous_end = *end;
    }
    let trailing = &markdown[previous_end..];
    if !trailing.trim().is_empty() {
        let title = "Additional context".to_owned();
        let section_id = unique_slug(&slugify(&title), &mut ids);
        sections.push(make_section(
            &section_id,
            &title,
            vec![title.clone()],
            trailing.to_owned(),
        ));
    }
    sections
}

struct TagToken {
    name: String,
    closing: bool,
    self_closing: bool,
}

fn scan_tags(line: &str) -> Vec<TagToken> {
    let mut tags = Vec::new();
    let mut rest = line;
    while let Some(open) = rest.find('<') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('>') else {
            break;
        };
        let token = rest[..close].trim();
        rest = &rest[close + 1..];
        if token.starts_with('!') || token.starts_with('?') || token.is_empty() {
            continue;
        }
        let closing = token.starts_with('/');
        let token = token.strip_prefix('/').unwrap_or(token).trim();
        let self_closing = token.ends_with('/');
        let token = token.strip_suffix('/').unwrap_or(token).trim();
        let name_end = token.find(char::is_whitespace).unwrap_or(token.len());
        let name = &token[..name_end];
        if !name.is_empty()
            && name.chars().all(|character| {
                character.is_ascii_alphanumeric() || character == '_' || character == '-'
            })
        {
            tags.push(TagToken {
                name: name.to_owned(),
                closing,
                self_closing,
            });
        }
    }
    tags
}

fn opening_fence(line: &str) -> Option<(char, usize)> {
    let fence_char = line.chars().next()?;
    if !matches!(fence_char, '`' | '~') {
        return None;
    }
    let fence_len = line
        .chars()
        .take_while(|character| *character == fence_char)
        .count();
    (fence_len >= 3).then_some((fence_char, fence_len))
}

fn is_closing_fence(line: &str, fence_char: char, fence_len: usize) -> bool {
    let count = line
        .chars()
        .take_while(|character| *character == fence_char)
        .count();
    count >= fence_len && line[count..].trim().is_empty()
}

fn title_from_tag(name: &str) -> String {
    name.replace(['_', '-'], " ")
        .split_whitespace()
        .map(|word| {
            let mut chars = word.chars();
            chars
                .next()
                .map(|first| first.to_uppercase().collect::<String>() + chars.as_str())
                .unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn make_section(section_id: &str, title: &str, path: Vec<String>, markdown: String) -> Section {
    Section {
        id: section_id.to_owned(),
        title: title.to_owned(),
        path,
        text: markdown_to_text(&markdown),
        markdown,
    }
}

fn markdown_to_text(markdown: &str) -> String {
    let mut text = String::new();
    for event in Parser::new_ext(markdown, Options::all()) {
        match event {
            Event::Text(value) | Event::Code(value) | Event::Html(value) => {
                text.push_str(&value);
                text.push(' ');
            }
            Event::SoftBreak | Event::HardBreak | Event::End(_) => text.push(' '),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn heading_level(level: HeadingLevel) -> u8 {
    match level {
        HeadingLevel::H1 => 1,
        HeadingLevel::H2 => 2,
        HeadingLevel::H3 => 3,
        HeadingLevel::H4 => 4,
        HeadingLevel::H5 => 5,
        HeadingLevel::H6 => 6,
    }
}

fn slugify(value: &str) -> String {
    let mut slug = String::new();
    let mut previous_was_separator = true;
    for character in value.chars().flat_map(char::to_lowercase) {
        if character.is_ascii_alphanumeric() {
            slug.push(character);
            previous_was_separator = false;
        } else if !previous_was_separator {
            slug.push('-');
            previous_was_separator = true;
        }
    }
    while slug.ends_with('-') {
        slug.pop();
    }
    if slug.is_empty() {
        "section".to_owned()
    } else {
        slug
    }
}

fn unique_slug(slug: &str, ids: &mut HashMap<String, usize>) -> String {
    let count = ids.entry(slug.to_owned()).or_insert(0);
    *count += 1;
    if *count == 1 {
        slug.to_owned()
    } else {
        format!("{slug}-{}", *count)
    }
}

#[cfg(test)]
mod tests {
    use crate::model::{FrontMatter, GuidelineType};

    use super::{parse_document, split_front_matter, split_sections};

    fn metadata(kind: GuidelineType) -> FrontMatter {
        FrontMatter {
            id: "guide".to_owned(),
            title: "Guide".to_owned(),
            summary: "A useful guide.".to_owned(),
            kind,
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
    fn parses_front_matter_and_crlf() {
        let (front_matter, body) = split_front_matter("---\r\nid: guide\r\n---\r\n# Title\r\n")
            .expect("front matter parses");
        assert!(front_matter.contains("id: guide"));
        assert!(body.starts_with("# Title"));
    }

    #[test]
    fn splits_sections_and_tracks_heading_path() {
        let document = parse_document(
            "---\nid: guide\ntitle: Guide\nsummary: A useful guide.\ntype: standard\nlanguages: [all]\nuse_cases: [all]\nproducts: [all]\nstatus: active\n---\nIntro.\n\n# First\n\nText.\n\n## Child\n\nMore text.\n\n# Second\n",
        )
        .expect("document parses");
        assert_eq!(document.sections.len(), 4);
        assert_eq!(document.sections[0].id, "introduction");
        assert_eq!(document.sections[2].path, ["First", "Child"]);
        assert_eq!(document.sections[3].title, "Second");
    }

    #[test]
    fn splits_context_xml_tags_but_ignores_fenced_examples() {
        let body = "Intro.\n\n<outer>\n  <inner>Text</inner>\n</outer>\n\n```xml\n<example>\n</example>\n```\n\n<second>\nValue\n</second>\n";
        let sections =
            split_sections(body, &metadata(GuidelineType::Context)).expect("sections parse");
        assert_eq!(sections.len(), 4);
        assert_eq!(sections[0].id, "introduction");
        assert_eq!(sections[1].id, "outer");
        assert_eq!(sections[2].title, "Additional context 1");
        assert!(sections[2].markdown.contains("<example>"));
        assert_eq!(sections[3].id, "second");
        assert!(sections[3].markdown.contains("Value"));
    }
}
