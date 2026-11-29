use std::{
    fs,
    path::{Path, PathBuf},
};

use quick_xml::{Reader, events::Event};

pub(super) fn resolve_uwp_icon_path(
    package_location: &Path,
    application_id: &str,
) -> Option<PathBuf> {
    let install_root = package_location.canonicalize().ok()?;
    let manifest = fs::read_to_string(install_root.join("AppxManifest.xml")).ok()?;
    let mut reader = Reader::from_str(&manifest);
    reader.config_mut().trim_text(true);
    let logo_attributes = [
        "Square44x44Logo",
        "Square71x71Logo",
        "Square150x150Logo",
        "Square310x310Logo",
        "Wide310x150Logo",
    ];
    let attribute_value =
        |element: &quick_xml::events::BytesStart<'_>, attribute_name: &str| -> Option<String> {
            element
                .attributes()
                .with_checks(false)
                .find_map(|attribute| {
                    let attribute = attribute.ok()?;
                    if attribute.key.local_name().as_ref() != attribute_name {
                        return None;
                    }
                    attribute
                        .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .ok()
                        .map(|value| value.into_owned())
                })
        };

    let mut selected_application = false;
    let mut logos = Vec::new();
    loop {
        match reader.read_event() {
            Ok(Event::Start(element)) | Ok(Event::Empty(element)) => {
                let local_name = element.name().local_name();
                if local_name.as_ref() == "Application" {
                    selected_application = attribute_value(&element, "Id")
                        .as_deref()
                        .is_some_and(|id| id.eq_ignore_ascii_case(application_id));
                } else if local_name.as_ref() == "VisualElements" && selected_application {
                    logos.extend(logo_attributes.iter().filter_map(|attribute| {
                        attribute_value(&element, attribute)
                            .filter(|value| !value.is_empty() && !value.starts_with("ms-resource:"))
                    }));
                }
            }
            Ok(Event::End(element)) => {
                if element.name().local_name().as_ref() == "Application" {
                    selected_application = false;
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => return None,
        }
        if !logos.is_empty() {
            break;
        }
    }

    let mut install_root_prefix = install_root.to_string_lossy().to_lowercase();
    if !install_root_prefix.ends_with(std::path::MAIN_SEPARATOR) {
        install_root_prefix.push(std::path::MAIN_SEPARATOR);
    }

    for logo in logos {
        let logo_path = install_root.join(logo);
        let mut candidates = vec![logo_path.clone()];
        let parent = logo_path.parent();
        let stem = logo_path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned());
        if let (Some(parent), Some(stem)) = (parent, stem)
            && let Ok(entries) = fs::read_dir(parent)
        {
            let mut matching_entries = entries
                .filter_map(Result::ok)
                .filter_map(|entry| {
                    let file_type = entry.file_type().ok()?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    (file_type.is_file() && name.to_lowercase().starts_with(&stem.to_lowercase()))
                        .then_some((entry.path(), name))
                })
                .collect::<Vec<_>>();
            matching_entries.sort_by(|left, right| {
                let priority = |name: &str| {
                    let lower_name = name.to_lowercase();
                    let has_variant = |variant: &str| {
                        lower_name.match_indices(variant).any(|(index, _)| {
                            lower_name.as_bytes().get(index.wrapping_sub(1)) == Some(&b'.')
                                && lower_name
                                    .as_bytes()
                                    .get(index + variant.len())
                                    .is_some_and(|character| {
                                        matches!(character, b'_' | b'.' | b'-')
                                    })
                        })
                    };
                    if has_variant("targetsize-44") || has_variant("targetsize-48") {
                        0
                    } else if has_variant("scale-100") {
                        1
                    } else {
                        2
                    }
                };
                priority(&left.1)
                    .cmp(&priority(&right.1))
                    .then_with(|| left.1.to_lowercase().cmp(&right.1.to_lowercase()))
            });
            candidates.extend(matching_entries.into_iter().map(|(path, _)| path));
        }

        for candidate in candidates {
            let Ok(resolved_path) = candidate.canonicalize() else {
                continue;
            };
            if !resolved_path.is_file() {
                continue;
            }
            let resolved_text = resolved_path.to_string_lossy().to_lowercase();
            if resolved_text.starts_with(&install_root_prefix) {
                return Some(resolved_path);
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "resolve_uwp_icon_path_tests.rs"]
mod tests;
