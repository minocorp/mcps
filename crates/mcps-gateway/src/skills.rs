use std::path::{Path, PathBuf};

use mcps_core::{
    crypto::{Vault, sha256_hex},
    types::{SkillFile, SkillSource, SkillSourceType},
};
use mcps_store::{Store, skills::UpsertSkillFileInput};
use serde_json::{Value, json};
use tokio::process::Command;
use uuid::Uuid;

use crate::{GatewayError, Result};

const MAX_SKILL_FILE_BYTES: usize = 256 * 1024;

pub async fn sync_git_source(store: &Store, vault: &Vault, source: &SkillSource) -> Result<usize> {
    if source.source_type != SkillSourceType::Git {
        return Err(GatewayError::BadRequest(
            "not a git skill source".to_owned(),
        ));
    }
    let repo_url = source
        .repo_url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .ok_or_else(|| GatewayError::BadRequest("missing repo_url".to_owned()))?;
    let branch = source.branch.as_deref().unwrap_or("main");
    let auth_token = store.get_skill_source_auth(vault, source.id).await?;
    let effective_url = inject_git_token(repo_url, auth_token.as_deref());

    let tmp_dir = std::env::temp_dir().join(format!("mcps-skill-{}", Uuid::now_v7()));
    let output = Command::new("git")
        .args([
            "clone",
            "--depth",
            "1",
            "--branch",
            branch,
            "--single-branch",
            &effective_url,
        ])
        .arg(&tmp_dir)
        .env("GIT_TERMINAL_PROMPT", "0")
        .output()
        .await
        .map_err(|e| GatewayError::Upstream(format!("git clone failed: {e}")))?;

    if !output.status.success() {
        tokio::fs::remove_dir_all(&tmp_dir).await.ok();
        let stderr = String::from_utf8_lossy(&output.stderr);
        let msg = format!("git clone error: {}", stderr.trim());
        store.set_skill_source_error(source.id, &msg).await.ok();
        return Err(GatewayError::Upstream(msg));
    }

    let commit_out = Command::new("git")
        .args(["rev-parse", "--short", "HEAD"])
        .current_dir(&tmp_dir)
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());

    let collected = collect_skills_from_dir(&tmp_dir).await;
    tokio::fs::remove_dir_all(&tmp_dir).await.ok();

    let files = collected?;
    let count = files.len();
    store
        .replace_skill_files(source.id, commit_out.as_deref(), &files)
        .await?;
    Ok(count)
}

fn inject_git_token(repo_url: &str, token: Option<&str>) -> String {
    let Some(tok) = token.filter(|t| !t.trim().is_empty()) else {
        return repo_url.to_owned();
    };
    if let Some(rest) = repo_url.strip_prefix("https://")
        && !rest.contains('@')
    {
        return format!("https://x-access-token:{tok}@{rest}");
    }
    repo_url.to_owned()
}

async fn collect_skills_from_dir(root: &Path) -> Result<Vec<UpsertSkillFileInput>> {
    let mut skill_dirs: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(mut entries) = tokio::fs::read_dir(&dir).await else {
            continue;
        };
        let mut has_skill_md = false;
        let mut subdirs: Vec<PathBuf> = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if name_str.starts_with('.') || name_str == "node_modules" || name_str == "target" {
                continue;
            }
            let path = entry.path();
            if let Ok(meta) = entry.metadata().await {
                if meta.is_file() && name_str == "SKILL.md" {
                    has_skill_md = true;
                } else if meta.is_dir() {
                    subdirs.push(path);
                }
            }
        }
        if has_skill_md {
            skill_dirs.push(dir);
        } else {
            stack.extend(subdirs);
        }
    }

    let mut out = Vec::new();
    for sdir in skill_dirs {
        let Some(skill_name) = sdir
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToOwned::to_owned)
        else {
            continue;
        };
        let skill_md_path = sdir.join("SKILL.md");
        let Ok(skill_md) = tokio::fs::read_to_string(&skill_md_path).await else {
            continue;
        };
        let description = extract_frontmatter_description(&skill_md);

        let mut file_stack: Vec<PathBuf> = vec![sdir.clone()];
        while let Some(cur) = file_stack.pop() {
            let Ok(mut rd) = tokio::fs::read_dir(&cur).await else {
                continue;
            };
            while let Ok(Some(entry)) = rd.next_entry().await {
                let path = entry.path();
                let Ok(meta) = entry.metadata().await else {
                    continue;
                };
                if meta.is_dir() {
                    if !entry.file_name().to_string_lossy().starts_with('.') {
                        file_stack.push(path);
                    }
                } else if meta.is_file() {
                    let Ok(bytes) = tokio::fs::read(&path).await else {
                        continue;
                    };
                    if bytes.len() > MAX_SKILL_FILE_BYTES {
                        continue;
                    }
                    let Ok(content) = String::from_utf8(bytes.clone()) else {
                        continue;
                    };
                    let Ok(rel) = path.strip_prefix(&sdir) else {
                        continue;
                    };
                    let rel_path = rel.to_string_lossy().replace('\\', "/");
                    let byte_size = i32::try_from(bytes.len()).unwrap_or(i32::MAX);
                    let sha256 = sha256_hex(&bytes);
                    out.push(UpsertSkillFileInput {
                        skill_name: skill_name.clone(),
                        rel_path,
                        description: description.clone(),
                        content,
                        byte_size,
                        sha256,
                    });
                }
            }
        }
    }

    Ok(out)
}

pub fn extract_frontmatter_description(markdown: &str) -> String {
    let trimmed = markdown.trim_start();
    let Some(rest) = trimmed.strip_prefix("---") else {
        return first_non_empty_line(trimmed);
    };
    let Some((frontmatter, _)) = rest.split_once("\n---") else {
        return first_non_empty_line(trimmed);
    };
    for line in frontmatter.lines() {
        let l = line.trim();
        if let Some(val) = l.strip_prefix("description:") {
            let clean = val.trim().trim_matches('"').trim_matches('\'');
            if !clean.is_empty() && clean != ">-" && clean != "|" {
                return clean.to_owned();
            }
        }
    }
    first_non_empty_line(trimmed)
}

fn first_non_empty_line(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("---") && !l.starts_with('#'))
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

pub fn skill_uri(source_slug: &str, skill_name: &str, rel_path: &str) -> String {
    format!("skill://{source_slug}/{skill_name}/{rel_path}")
}

pub fn build_sep2640_skills_list(files: &[SkillFile]) -> Value {
    let mut grouped: std::collections::BTreeMap<(String, String), Vec<&SkillFile>> =
        std::collections::BTreeMap::new();
    for f in files {
        grouped
            .entry((f.source_slug.clone(), f.skill_name.clone()))
            .or_default()
            .push(f);
    }

    let skills: Vec<Value> = grouped
        .into_iter()
        .map(|((source_slug, skill_name), group)| {
            let description = group
                .iter()
                .find(|f| f.rel_path == "SKILL.md")
                .map_or("", |f| f.description.as_str());
            let resources: Vec<Value> = group
                .iter()
                .map(|f| {
                    let is_md = Path::new(&f.rel_path)
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"));
                    json!({
                        "uri": skill_uri(&source_slug, &skill_name, &f.rel_path),
                        "name": f.rel_path,
                        "mimeType": if is_md { "text/markdown" } else { "text/plain" },
                        "byteSize": f.byte_size,
                        "sha256": f.sha256,
                    })
                })
                .collect();
            json!({
                "uri": format!("skill://{source_slug}/{skill_name}"),
                "name": skill_name,
                "description": description,
                "resources": resources,
            })
        })
        .collect();

    json!({ "skills": skills })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_description_from_frontmatter() {
        let md = "---\nname: buzz\ndescription: \"Interact with Buzz workspace\"\n---\n# Buzz\n";
        assert_eq!(
            extract_frontmatter_description(md),
            "Interact with Buzz workspace"
        );
    }
}
