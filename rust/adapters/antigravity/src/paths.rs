use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

use ccusage_adapter_common::roots::{self, RootsEnv};
use ccusage_adapter_common::{collect_files_with_extension, dir_entries};
use ccusage_core::Diagnostics;

use crate::Result;

pub(super) const ANTIGRAVITY_DATA_DIR_ENV: &str = "ANTIGRAVITY_DATA_DIR";
const T3CODE_HOME_ENV: &str = "T3CODE_HOME";

const DEFAULT_ANTIGRAVITY_ROOTS: [&str; 6] = [
    ".gemini/antigravity",
    ".gemini/antigravity-cli",
    ".gemini/antigravity-ide",
    ".gemini/antigravity-backup",
    ".gemini/antigravity-acp",
    ".config/antigravity",
];

const T3CODE_STATE_DIRS: [&str; 2] = ["userdata", "dev"];

fn conversation_dirs(diagnostics: &Diagnostics, debug: bool) -> Vec<PathBuf> {
    roots::directories(
        RootsEnv::List(ANTIGRAVITY_DATA_DIR_ENV)
            .configured()
            .map(|paths| {
                paths
                    .into_iter()
                    .map(custom_conversation_dir)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_else(|| {
                roots::default_candidates(debug, || default_conversation_dirs(diagnostics))
            }),
    )
}

fn default_conversation_dirs(diagnostics: &Diagnostics) -> Vec<PathBuf> {
    let home = crate::cli::home::home_dir();
    let mut dirs: Vec<PathBuf> = home
        .iter()
        .flat_map(|home| {
            DEFAULT_ANTIGRAVITY_ROOTS.map(|root| home.join(root).join("conversations"))
        })
        .collect();
    dirs.extend(t3code_conversation_dirs(home.as_deref(), diagnostics));
    dirs
}

fn t3code_conversation_dirs(home: Option<&Path>, diagnostics: &Diagnostics) -> Vec<PathBuf> {
    let mut bases = RootsEnv::Single(T3CODE_HOME_ENV)
        .configured()
        .unwrap_or_default();
    if let Some(home) = home {
        bases.push(home.join(".t3"));
    }

    let mut dirs = Vec::new();
    for base in bases {
        for state_dir in T3CODE_STATE_DIRS {
            let profiles_dir = base.join(state_dir).join("providers").join("antigravity");
            for (profile, _) in dir_entries(&profiles_dir, diagnostics) {
                dirs.push(profile.join("antigravity-acp").join("conversations"));
            }
        }
    }
    dirs
}

fn custom_conversation_dir(root: PathBuf) -> PathBuf {
    let nested = root.join("conversations");
    if nested.is_dir() { nested } else { root }
}

pub(super) fn conversation_db_paths(
    diagnostics: &Diagnostics,
    debug: bool,
) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    let mut seen = HashSet::new();
    for dir in conversation_dirs(diagnostics, debug) {
        let mut files = Vec::new();
        collect_files_with_extension(&dir, "db", &mut files, diagnostics);
        for path in files {
            let canonical_path = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
            if seen.insert(canonical_path) {
                paths.push(path);
            }
        }
    }
    paths.sort();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use ccusage_test_support::{Environment, fs_fixture};

    use super::*;

    #[test]
    fn discovers_databases_from_independent_roots() {
        let fixture = fs_fixture!({
            ".gemini/antigravity/conversations/ide.db": "",
            ".gemini/antigravity-cli/conversations/cli.db": "",
            ".gemini/antigravity-ide/conversations/ide-alt.db": "",
            ".gemini/antigravity-backup/conversations/backup.db": "",
            ".gemini/antigravity-acp/conversations/acp.db": "",
            ".config/antigravity/conversations/config.db": "",
        });
        Environment::with_vars([
            (ANTIGRAVITY_DATA_DIR_ENV, None),
            (T3CODE_HOME_ENV, None),
            ("HOME", Some(OsString::from(fixture.root()))),
            ("USERPROFILE", Some(OsString::from(fixture.root()))),
        ])
        .run(|| {
            let paths = conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap();

            assert_eq!(paths.len(), 6);
            assert!(paths.iter().all(|path| path.extension().unwrap() == "db"));
        })
    }

    #[test]
    fn discovers_t3code_antigravity_acp_profiles() {
        let fixture = fs_fixture!({
            ".gemini/antigravity-cli/conversations/cli.db": "",
            ".t3/userdata/providers/antigravity/profile-a/antigravity-acp/conversations/a.db": "",
            ".t3/userdata/providers/antigravity/profile-a/antigravity-acp/conversation_summaries.db": "",
            ".t3/userdata/providers/antigravity/profile-empty/antigravity-acp/conversation_summaries.db": "",
            ".t3/dev/providers/antigravity/profile-dev/antigravity-acp/conversations/dev.db": "",
        });
        Environment::with_vars([
            (ANTIGRAVITY_DATA_DIR_ENV, None),
            (T3CODE_HOME_ENV, None),
            ("HOME", Some(OsString::from(fixture.root()))),
            ("USERPROFILE", Some(OsString::from(fixture.root()))),
        ])
        .run(|| {
            let paths = conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap();

            assert_eq!(
                paths,
                vec![
                    fixture.path(".gemini/antigravity-cli/conversations/cli.db"),
                    fixture.path(
                        ".t3/dev/providers/antigravity/profile-dev/antigravity-acp/conversations/dev.db"
                    ),
                    fixture.path(
                        ".t3/userdata/providers/antigravity/profile-a/antigravity-acp/conversations/a.db"
                    ),
                ]
            );
        })
    }

    #[test]
    fn discovers_t3code_profiles_from_t3code_home() {
        let fixture = fs_fixture!({
            "custom-t3/userdata/providers/antigravity/p1/antigravity-acp/conversations/custom.db": "",
            ".t3/userdata/providers/antigravity/p2/antigravity-acp/conversations/default.db": "",
        });
        Environment::with_vars([
            (ANTIGRAVITY_DATA_DIR_ENV, None),
            (T3CODE_HOME_ENV, Some(OsString::from("~/custom-t3"))),
            ("HOME", Some(OsString::from(fixture.root()))),
            ("USERPROFILE", Some(OsString::from(fixture.root()))),
        ])
        .run(|| {
            let paths = conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap();

            assert_eq!(
                paths,
                vec![
                    fixture.path(
                        ".t3/userdata/providers/antigravity/p2/antigravity-acp/conversations/default.db"
                    ),
                    fixture.path(
                        "custom-t3/userdata/providers/antigravity/p1/antigravity-acp/conversations/custom.db"
                    ),
                ]
            );
        });
        Environment::with_vars([
            (
                ANTIGRAVITY_DATA_DIR_ENV,
                Some(OsString::from(fixture.path("custom-t3/userdata/providers/antigravity/p1/antigravity-acp"))),
            ),
            (T3CODE_HOME_ENV, Some(OsString::from("~/custom-t3"))),
            ("HOME", Some(OsString::from(fixture.root()))),
            ("USERPROFILE", Some(OsString::from(fixture.root()))),
        ])
        .run(|| {
            assert_eq!(
                conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap(),
                vec![fixture.path(
                    "custom-t3/userdata/providers/antigravity/p1/antigravity-acp/conversations/custom.db"
                )]
            );
        })
    }

    #[test]
    fn accepts_conversation_directory_and_parent_directory_overrides() {
        let fixture = fs_fixture!({
            "parent/conversations/parent.db": "",
            "direct/conversation.db": "",
        });
        let override_value = format!(
            "{},{}",
            fixture.path("parent").display(),
            fixture.path("direct").display()
        );
        Environment::with_vars([(
            ANTIGRAVITY_DATA_DIR_ENV,
            Some(OsString::from(override_value)),
        )])
        .run(|| {
            let paths = conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap();

            assert_eq!(
                paths,
                vec![
                    fixture.path("direct/conversation.db"),
                    fixture.path("parent/conversations/parent.db"),
                ]
            );
        })
    }

    #[test]
    fn deduplicates_canonicalized_override_aliases() {
        let fixture = fs_fixture!({
            "conversations/session.db": "",
        });
        let override_value = format!(
            "{},{}",
            fixture.root().display(),
            fixture.path("conversations/..").display()
        );
        Environment::with_vars([(
            ANTIGRAVITY_DATA_DIR_ENV,
            Some(OsString::from(override_value)),
        )])
        .run(|| {
            assert_eq!(
                conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap(),
                vec![fixture.path("conversations/session.db")]
            );
        })
    }

    #[test]
    fn skips_default_roots_without_a_conversations_directory() {
        let fixture = fs_fixture!({
            ".gemini/antigravity-cli/conversation_summaries.db": "",
            ".gemini/antigravity-cli/conversations/session.db": "",
            ".gemini/antigravity/conversation_summaries.db": "",
        });
        Environment::with_vars([
            (ANTIGRAVITY_DATA_DIR_ENV, None),
            (T3CODE_HOME_ENV, None),
            ("HOME", Some(OsString::from(fixture.root()))),
            ("USERPROFILE", Some(OsString::from(fixture.root()))),
        ])
        .run(|| {
            assert_eq!(
                conversation_db_paths(&Diagnostics::new("antigravity"), false).unwrap(),
                vec![fixture.path(".gemini/antigravity-cli/conversations/session.db")]
            );
        })
    }
}
