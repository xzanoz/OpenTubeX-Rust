//! GitLab issue templates rendered from the GitHub issue forms, ported from
//! `_scripts/github/gitlabIssueTemplates.mjs`.
//!
//! GitLab has no issue forms, so the forms render as Markdown templates.
//! Reading the form files, parsing their YAML and writing the templates
//! stay with the caller; the parsed forms and the config's contact links
//! arrive as the structs below. The unit tests mirror the template cases in
//! `tests/unit/gitlab-issue-sync.test.mjs`, which checks the committed
//! templates against this rendering.

/// The directory the GitHub issue forms live in, relative to the repository.
pub const GITHUB_DIRECTORY: &str = ".github/ISSUE_TEMPLATE";
/// The directory the rendered GitLab templates live in.
pub const GITLAB_DIRECTORY: &str = ".gitlab/issue_templates";

/// One parsed GitHub issue form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueForm {
    pub name: String,
    pub body: Vec<IssueField>,
}

/// One field of an issue form, with the attributes the renderer reads.
/// Missing attributes are `None`, as in the YAML.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueField {
    pub field_type: String,
    pub label: Option<String>,
    pub description: Option<String>,
    pub placeholder: Option<String>,
    pub value: Option<String>,
    pub multiple: bool,
    pub required: bool,
    pub options: Vec<IssueOption>,
}

impl IssueField {
    pub fn new(field_type: impl Into<String>) -> Self {
        Self {
            field_type: field_type.into(),
            label: None,
            description: None,
            placeholder: None,
            value: None,
            multiple: false,
            required: false,
            options: Vec::new(),
        }
    }
}

/// One option of a checkboxes or dropdown field. Dropdown options are plain
/// strings in the form, so their `required` is always false.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueOption {
    pub label: String,
    pub required: bool,
}

/// A contact link from the form config, for the chooser template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContactLink {
    pub name: String,
    pub url: String,
    pub about: String,
}

/// Which files in the GitHub directory are issue forms: the `.yml`/`.yaml`
/// files other than `config.yml`, in sorted order.
pub fn issue_form_files(files: &[String]) -> Vec<String> {
    let mut forms: Vec<String> = files
        .iter()
        .filter(|file| {
            (file.ends_with(".yml") || file.ends_with(".yaml")) && file.as_str() != "config.yml"
        })
        .cloned()
        .collect();
    forms.sort();
    forms
}

fn comment(lines: &[Option<String>]) -> Result<Vec<String>, String> {
    let text = lines
        .iter()
        .filter_map(|line| line.as_deref())
        .filter(|line| !line.is_empty())
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n");
    if text.is_empty() {
        return Ok(Vec::new());
    }
    if text.contains("-->") {
        return Err(format!("Issue form text cannot contain \"-->\": {text}"));
    }
    Ok(vec![if text.contains('\n') {
        format!("<!--\n{text}\n-->")
    } else {
        format!("<!-- {text} -->")
    }])
}

fn render_field(field: &IssueField) -> Result<String, String> {
    if field.field_type == "markdown" {
        return Ok(field
            .value
            .as_deref()
            .unwrap_or_default()
            .trim()
            .to_string());
    }
    let required = field.required.then(|| "Required.".to_string());
    let mut lines = vec![format!(
        "### {}",
        field.label.as_deref().unwrap_or_default()
    )];
    match field.field_type.as_str() {
        "checkboxes" => {
            lines.extend(comment(&[field.description.clone()])?);
            lines.extend(field.options.iter().map(|option| {
                format!(
                    "- [ ] {}{}",
                    option.label,
                    if option.required { " (required)" } else { "" }
                )
            }));
        }
        "dropdown" => {
            lines.extend(comment(&[
                field.description.clone(),
                Some(
                    if field.multiple {
                        "Check all that apply."
                    } else {
                        "Check one."
                    }
                    .to_string(),
                ),
                required,
            ])?);
            lines.extend(
                field
                    .options
                    .iter()
                    .map(|option| format!("- [ ] {}", option.label)),
            );
        }
        "input" | "textarea" | "upload" => {
            let example = field.placeholder.as_ref().map(|placeholder| {
                let placeholder = placeholder.trim();
                let placeholder = placeholder.strip_prefix("e.g. ").unwrap_or(placeholder);
                format!("Example:\n{placeholder}")
            });
            lines.extend(comment(&[field.description.clone(), example, required])?);
            // Prefilled text, such as an empty code block for a pasted report.
            if let Some(value) = &field.value {
                if !value.trim().is_empty() {
                    lines.push(value.trim_end().to_string());
                }
            }
        }
        other => return Err(format!("Unsupported issue form field type: {other}")),
    }
    Ok(lines.join("\n"))
}

/// GitLab preselects `Default.md` but cannot require a template, so it
/// stands in for GitHub's template chooser and asks reporters to pick a
/// real one.
fn render_chooser(names: &[String], contact_links: &[ContactLink]) -> String {
    let list = names
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(" or ");
    [
        format!(
            "**Choose the {list} template from the template dropdown. It replaces this text.**"
        ),
        "Something else?".to_string(),
        contact_links
            .iter()
            .map(|link| format!("- [{}]({}): {}", link.name, link.url, link.about))
            .collect::<Vec<_>>()
            .join("\n"),
    ]
    .join("\n\n")
        + "\n"
}

/// The GitLab templates: each form's file name mapped to its contents, with
/// the `Default.md` chooser last, as in the JavaScript `Map`.
pub fn render_templates(
    forms: &[IssueForm],
    contact_links: &[ContactLink],
) -> Result<Vec<(String, String)>, String> {
    let mut templates = Vec::new();
    for form in forms {
        let rendered = form
            .body
            .iter()
            .map(render_field)
            .collect::<Result<Vec<_>, _>>()?
            .join("\n\n");
        templates.push((format!("{}.md", form.name), format!("{rendered}\n")));
    }
    let names: Vec<String> = forms.iter().map(|form| form.name.clone()).collect();
    templates.push((
        "Default.md".to_string(),
        render_chooser(&names, contact_links),
    ));
    Ok(templates)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(field_type: &str, label: &str) -> IssueField {
        IssueField {
            label: Some(label.to_string()),
            ..IssueField::new(field_type)
        }
    }

    #[test]
    fn renders_each_field_type() {
        let mut markdown = IssueField::new("markdown");
        markdown.value = Some("  Intro text.  ".to_string());
        let mut checkboxes = field("checkboxes", "Checks");
        checkboxes.description = Some("Tick them.".to_string());
        checkboxes.options = vec![
            IssueOption {
                label: "One".to_string(),
                required: true,
            },
            IssueOption {
                label: "Two".to_string(),
                required: false,
            },
        ];
        let mut dropdown = field("dropdown", "Pick");
        dropdown.multiple = true;
        dropdown.required = true;
        dropdown.options = vec![IssueOption {
            label: "A".to_string(),
            required: false,
        }];
        let mut input = field("input", "Version");
        input.placeholder = Some("e.g. 1.2.3".to_string());
        input.required = true;
        let mut textarea = field("textarea", "Details");
        textarea.value = Some("```\n```\n".to_string());
        let form = IssueForm {
            name: "Bug report".to_string(),
            body: vec![markdown, checkboxes, dropdown, input, textarea],
        };
        let templates = render_templates(&[form], &[]).unwrap();
        assert_eq!(templates[0].0, "Bug report.md");
        assert_eq!(
            templates[0].1,
            "Intro text.\n\n\
             ### Checks\n<!-- Tick them. -->\n- [ ] One (required)\n- [ ] Two\n\n\
             ### Pick\n<!--\nCheck all that apply.\nRequired.\n-->\n- [ ] A\n\n\
             ### Version\n<!--\nExample:\n1.2.3\nRequired.\n-->\n\n\
             ### Details\n```\n```\n"
        );
    }

    #[test]
    fn chooser_lists_templates_and_contact_links() {
        let forms = vec![
            IssueForm {
                name: "Bug".to_string(),
                body: Vec::new(),
            },
            IssueForm {
                name: "Feature".to_string(),
                body: Vec::new(),
            },
        ];
        let links = vec![ContactLink {
            name: "Chat".to_string(),
            url: "https://example.com".to_string(),
            about: "Ask there".to_string(),
        }];
        let templates = render_templates(&forms, &links).unwrap();
        assert_eq!(templates.len(), 3);
        assert_eq!(
            templates[2],
            (
                "Default.md".to_string(),
                "**Choose the \"Bug\" or \"Feature\" template from the template dropdown. \
                 It replaces this text.**\n\nSomething else?\n\n\
                 - [Chat](https://example.com): Ask there\n"
                    .to_string()
            )
        );
    }

    #[test]
    fn rejects_comment_breakers_and_unknown_field_types() {
        let mut input = field("input", "Version");
        input.description = Some("close --> here".to_string());
        let form = IssueForm {
            name: "Bug".to_string(),
            body: vec![input],
        };
        assert_eq!(
            render_templates(&[form], &[]).unwrap_err(),
            "Issue form text cannot contain \"-->\": close --> here"
        );
        let form = IssueForm {
            name: "Bug".to_string(),
            body: vec![field("mystery", "What")],
        };
        assert_eq!(
            render_templates(&[form], &[]).unwrap_err(),
            "Unsupported issue form field type: mystery"
        );
    }

    #[test]
    fn selects_form_files_sorted_without_the_config() {
        let files: Vec<String> = ["config.yml", "feature.yaml", "bug.yml", "notes.md"]
            .iter()
            .map(|file| file.to_string())
            .collect();
        assert_eq!(issue_form_files(&files), vec!["bug.yml", "feature.yaml"]);
        assert_eq!(GITHUB_DIRECTORY, ".github/ISSUE_TEMPLATE");
        assert_eq!(GITLAB_DIRECTORY, ".gitlab/issue_templates");
    }
}
