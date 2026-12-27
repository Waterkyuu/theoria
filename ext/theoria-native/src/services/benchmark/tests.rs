use super::{BenchmarkService, remove_managed_files};
use crate::db::{connection::connect_sqlite, migration::Migrator};
use crate::errors::AppError;
use crate::libs::benchmark_verifier::{BenchmarkVerifier, SystemBenchmarkVerifier};
use crate::models::domain::benchmark::{
    BenchmarkCase, BenchmarkCheck, BenchmarkDocument, BenchmarkFile,
};
use crate::models::domain::benchmark_task::BenchmarkEvaluationReport;
use crate::models::domain::workspace::{NewWorkspace, WorkspaceSourceKind};
use crate::repositories::benchmark::BenchmarkRepository;
use crate::repositories::workspace::WorkspaceRepository;
use sea_orm_migration::MigratorTrait;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn verifier() -> Arc<dyn BenchmarkVerifier> {
    Arc::new(SystemBenchmarkVerifier::default())
}

#[test]
fn managed_file_cleanup_attempts_every_path_after_a_failure() {
    crate::RUNTIME.block_on(async {
        let root = std::env::temp_dir().join(format!(
            "theoria-benchmark-cleanup-{}-{}",
            std::process::id(),
            super::IDENTIFIER_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let undeletable_as_file = root.join("directory");
        let later_file = root.join("later-file");
        std::fs::create_dir_all(&undeletable_as_file).expect("directory fixture");
        std::fs::write(&later_file, "fixture").expect("file fixture");

        let result = remove_managed_files([undeletable_as_file, later_file.clone()]).await;
        let later_file_exists = later_file.exists();
        std::fs::remove_dir_all(root).expect("fixture cleanup");

        assert_eq!(result, Err(AppError::BenchmarkAssetUnavailable));
        assert!(
            !later_file_exists,
            "cleanup must continue after one failure"
        );
    });
}

#[derive(Debug)]
struct RejectingVerifier;

impl BenchmarkVerifier for RejectingVerifier {
    fn available(&self) -> bool {
        true
    }

    fn validate(&self, _script: &Path) -> Result<(), AppError> {
        Err(AppError::InvalidBenchmark)
    }

    fn evaluate(
        &self,
        _script: &Path,
        _workspace: &Path,
    ) -> Result<BenchmarkEvaluationReport, AppError> {
        unreachable!("publication must not execute validators")
    }
}

#[test]
fn draft_summary_does_not_decode_case_bodies() {
    crate::RUNTIME.block_on(async {
        use sea_orm::ConnectionTrait;
        let database = connect_sqlite("sqlite::memory:").await.unwrap();
        Migrator::up(&database, None).await.unwrap();
        database
            .execute_unprepared(
                r#"INSERT INTO benchmark_drafts (id,revision,content_json,updated_at_ms)
               VALUES ('draft',3,'{"name":"Example","cases":[{"unreadable":true}]}',1)"#,
            )
            .await
            .unwrap();
        let service = BenchmarkService::new(
            BenchmarkRepository::new(database.clone()),
            PathBuf::new(),
            verifier(),
        );
        let drafts = service.drafts(0).await.unwrap();
        assert_eq!(drafts[0].name, "Example");
        assert_eq!(drafts[0].case_count, 1);
        assert_eq!(drafts[0].revision, 3);
        assert!(service.drafts(1).await.unwrap().is_empty());
        database.close().await.unwrap();
    });
}

#[test]
fn incomplete_draft_is_saved_but_cannot_be_published() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:")
            .await
            .expect("database should open");
        Migrator::up(&database, None)
            .await
            .expect("schema should initialize");
        let service = BenchmarkService::new(
            BenchmarkRepository::new(database.clone()),
            PathBuf::new(),
            verifier(),
        );
        let draft = service
            .save_draft(
                None,
                None,
                None,
                BenchmarkDocument {
                    runner: Default::default(),
                    schema_version: 1,
                    name: String::new(),
                    description: String::new(),
                    tag_id: None,
                    source: None,
                    cases: vec![],
                },
            )
            .await
            .expect("incomplete draft should save");
        let error = service
            .publish(&draft.id, draft.revision)
            .await
            .expect_err("incomplete draft must not publish");
        let AppError::BenchmarkValidationFailed(issues) = error else {
            panic!("publication should preserve validation issues");
        };
        assert!(
            issues
                .iter()
                .any(|issue| issue.field == "name" && issue.code == "invalid_name")
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.field == "cases" && issue.code == "invalid_case_count")
        );
        assert_eq!(
            service
                .draft(&draft.id)
                .await
                .expect("draft must remain")
                .document,
            draft.document
        );
        database.close().await.expect("database should close");
    });
}

#[test]
fn editing_a_benchmark_reopens_its_existing_draft() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:")
            .await
            .expect("database should open");
        Migrator::up(&database, None)
            .await
            .expect("schema should initialize");
        let service = BenchmarkService::new(
            BenchmarkRepository::new(database.clone()),
            PathBuf::new(),
            verifier(),
        );
        let tag = service.create_tag("Code", "Code").await.expect("tag");
        let document = BenchmarkDocument {
            runner: Default::default(),
            schema_version: 1,
            name: "Personal suite".to_string(),
            description: "Editable benchmark".to_string(),
            tag_id: Some(tag.id),
            source: None,
            cases: vec![BenchmarkCase {
                name: "One".to_string(),
                prompt: "Return 42".to_string(),
                timeout_minutes: 1,
                input_files: Vec::new(),
                checks: vec![BenchmarkCheck::Answer {
                    expected: "42".to_string(),
                }],
            }],
        };
        let initial = service
            .save_draft(None, None, None, document.clone())
            .await
            .expect("initial draft");
        let published = service
            .publish(&initial.id, initial.revision)
            .await
            .expect("published benchmark");
        let mut edited_document = document.clone();
        edited_document.cases[0].prompt = "Return forty-two".to_string();
        let existing = service
            .save_draft(
                None,
                None,
                Some(published.summary.id.clone()),
                edited_document.clone(),
            )
            .await
            .expect("linked draft");

        let reopened = service
            .save_draft(None, None, Some(published.summary.id), document)
            .await
            .expect("existing linked draft should reopen");

        assert_eq!(reopened.id, existing.id);
        assert_eq!(reopened.revision, existing.revision);
        assert_eq!(reopened.document, edited_document);
        database.close().await.expect("database should close");
    });
}

#[test]
fn publication_reports_the_exact_invalid_python_check() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:")
            .await
            .expect("database should open");
        Migrator::up(&database, None)
            .await
            .expect("schema should initialize");
        let root = std::env::temp_dir().join(format!(
            "theoria-benchmark-publish-{}-{}",
            std::process::id(),
            super::IDENTIFIER_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("benchmark-assets")).expect("asset directory");
        std::fs::write(
            root.join("benchmark-assets/asset-script"),
            "def other(workspace):\n    return {}\n",
        )
        .expect("script fixture");
        let service = BenchmarkService::new(
            BenchmarkRepository::new(database.clone()),
            root.clone(),
            Arc::new(RejectingVerifier),
        );
        let tag = service.create_tag("Python", "Code").await.expect("tag");
        let draft = service
            .save_draft(
                None,
                None,
                None,
                BenchmarkDocument {
                    runner: Default::default(),
                    schema_version: 1,
                    name: "Python suite".to_string(),
                    description: "Validate output".to_string(),
                    tag_id: Some(tag.id),
                    source: None,
                    cases: vec![BenchmarkCase {
                        name: "One".to_string(),
                        prompt: "Create a report".to_string(),
                        timeout_minutes: 5,
                        input_files: Vec::new(),
                        checks: vec![BenchmarkCheck::Python {
                            script: BenchmarkFile {
                                path: "validator.py".to_string(),
                                asset_id: "asset-script".to_string(),
                            },
                        }],
                    }],
                },
            )
            .await
            .expect("draft");

        let AppError::BenchmarkValidationFailed(issues) = service
            .publish(&draft.id, draft.revision)
            .await
            .expect_err("invalid Python must not publish")
        else {
            panic!("invalid Python should return field-addressable validation");
        };
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].field, "cases.0.checks.0.script");
        assert_eq!(issues[0].code, "invalid_python");

        std::fs::remove_dir_all(root).expect("fixture cleanup");
        database.close().await.expect("database should close");
    });
}
#[test]
fn publishes_complete_cases_and_mounts_one_fixed_version() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:")
            .await
            .expect("database should open");
        Migrator::up(&database, None)
            .await
            .expect("schema should initialize");
        WorkspaceRepository::new(database.clone())
            .create(NewWorkspace {
                id: "workspace-1".to_string(),
                name: "Workspace".to_string(),
                source_kind: WorkspaceSourceKind::External,
                source_path: PathBuf::from("fixture"),
                created_at_ms: 1,
            })
            .await
            .expect("workspace metadata should save");
        let service = BenchmarkService::new(
            BenchmarkRepository::new(database.clone()),
            PathBuf::new(),
            verifier(),
        );
        let tag = service
            .create_tag("Code", "Code")
            .await
            .expect("tag should save");
        let document = BenchmarkDocument {
            runner: Default::default(),
            schema_version: 1,
            name: "Case_% suite".to_string(),
            description: "Two cases".to_string(),
            tag_id: Some(tag.id.clone()),
            source: None,
            cases: ["One", "Two"]
                .into_iter()
                .map(|name| BenchmarkCase {
                    name: name.to_string(),
                    prompt: "Return 42".to_string(),
                    timeout_minutes: 10,
                    input_files: Vec::new(),
                    checks: vec![BenchmarkCheck::Answer {
                        expected: "42".to_string(),
                    }],
                })
                .collect(),
        };
        let draft = service
            .save_draft(None, None, None, document.clone())
            .await
            .expect("draft should save");
        let saved = service
            .save_draft(Some(draft.id.clone()), Some(1), None, document.clone())
            .await
            .expect("current revision should save");
        assert_eq!(saved.revision, 2);
        assert_eq!(
            service
                .save_draft(Some(draft.id.clone()), Some(1), None, document.clone())
                .await,
            Err(AppError::BenchmarkConflict)
        );
        assert_eq!(
            service
                .draft(&draft.id)
                .await
                .expect("current draft should remain"),
            saved
        );
        let published = service
            .publish(&draft.id, 2)
            .await
            .expect("complete suite should publish");
        assert_eq!(published.summary.case_count, 2);
        assert_eq!(published.document.cases, document.cases);
        assert_eq!(
            service.draft(&draft.id).await,
            Err(AppError::BenchmarkNotFound)
        );
        let mut updated_document = document.clone();
        updated_document.cases[0].prompt = "Return forty-two".to_string();
        let update_draft = service
            .save_draft(
                None,
                None,
                Some(published.summary.id.clone()),
                updated_document.clone(),
            )
            .await
            .expect("personal definition should be editable");
        assert_eq!(
            update_draft.benchmark_id.as_deref(),
            Some(published.summary.id.as_str())
        );
        let updated = service
            .publish(&update_draft.id, update_draft.revision)
            .await
            .expect("edit should publish a new version");
        assert_eq!(updated.summary.id, published.summary.id);
        assert_eq!(updated.version_number, 2);
        assert_eq!(updated.document, updated_document);
        let mut plain = document;
        plain.name = "Plain suite".to_string();
        let other = service
            .save_draft(None, None, None, plain)
            .await
            .expect("second draft should save");
        let other_published = service
            .publish(&other.id, 1)
            .await
            .expect("second suite should publish");
        let filtered = service
            .list(
                "%",
                std::slice::from_ref(&tag.id),
                Some("myself"),
                "newest",
                0,
            )
            .await
            .expect("literal search should run");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].id, published.summary.id);
        let ordered = service
            .list("", &[], None, "alphabetical", 0)
            .await
            .expect("sort");
        assert_eq!(ordered[0].id, published.summary.id);
        let mounted = service
            .mount(
                "workspace-1".to_string(),
                published.summary.id.clone(),
                published.version_id.clone(),
            )
            .await
            .expect("version should mount");
        let repeated = service
            .mount(
                "workspace-1".to_string(),
                published.summary.id.clone(),
                published.version_id.clone(),
            )
            .await
            .expect("repeated mount should succeed");
        assert_eq!(mounted, repeated);
        let other_mount = service
            .mount(
                "workspace-1".to_string(),
                other_published.summary.id,
                other_published.version_id,
            )
            .await
            .expect("second version should mount");
        let pinned = service
            .set_mount_pin("workspace-1", &mounted.id, true)
            .await
            .expect("mount should pin");
        assert!(pinned.pinned_at_ms.is_some());
        let mounts = service.mounts("workspace-1", 0).await.unwrap();
        assert_eq!(mounts[0].id, mounted.id);
        assert_eq!(mounts[0].name, updated.summary.name);
        assert_eq!(mounts[0].version_id, published.version_id);
        assert_eq!(mounts[1].name, "Plain suite");
        assert!(service.mounts("workspace-1", 1).await.unwrap().is_empty());
        let updated_mount = service
            .update_mount("workspace-1", &mounted.id, &updated.version_id)
            .await
            .expect("mount should update explicitly");
        assert_eq!(updated_mount.version_id, updated.version_id);
        assert_eq!(
            service
                .mounts("workspace-1", 0)
                .await
                .expect("mounts should list")
                .len(),
            2
        );
        service
            .unmount("workspace-1", &mounted.id)
            .await
            .expect("mount should detach");
        service
            .unmount("workspace-1", &other_mount.id)
            .await
            .expect("second mount should detach");
        assert!(
            service
                .mounts("workspace-1", 0)
                .await
                .expect("mounts should list")
                .is_empty()
        );
        let historical = service
            .detail(&published.summary.id, Some(&published.version_id))
            .await
            .expect("published version must remain");
        assert_eq!(historical.version_id, published.version_id);
        assert_eq!(historical.version_number, published.version_number);
        assert_eq!(historical.document.cases, published.document.cases);
        let archived = service
            .archive(&published.summary.id)
            .await
            .expect("personal benchmark should archive");
        assert!(archived.summary.archived);
        assert!(
            service
                .list("", &[], None, "newest", 0)
                .await
                .expect("catalog")
                .iter()
                .all(|item| item.id != published.summary.id)
        );
        assert_eq!(
            service
                .mount(
                    "workspace-1".to_string(),
                    published.summary.id.clone(),
                    updated.version_id,
                )
                .await,
            Err(AppError::BenchmarkReadOnly)
        );
        database.close().await.expect("database should close");
    });
}

#[test]
fn imports_a_theoria_folder_and_copies_every_referenced_asset() {
    crate::RUNTIME.block_on(async {
        let database = connect_sqlite("sqlite::memory:")
            .await
            .expect("database should open");
        Migrator::up(&database, None)
            .await
            .expect("schema should initialize");
        let root = std::env::temp_dir().join(format!(
            "theoria-benchmark-import-{}-{}",
            std::process::id(),
            super::IDENTIFIER_SEQUENCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        let source = root.join("source");
        let storage = root.join("storage");
        std::fs::create_dir_all(source.join("files")).expect("source directory");
        std::fs::write(source.join("files/input.txt"), "fixture input").expect("input file");
        std::fs::write(source.join("validator.py"), "print('validator')").expect("validator");
        std::fs::write(
            source.join("benchmark.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "schemaVersion": 1,
                "name": "Imported suite",
                "description": "Imported from a portable template",
                "source": "fixture-suite",
                "cases": [{
                    "name": "One",
                    "prompt": "Create output.json",
                    "timeoutMinutes": 5,
                    "inputFiles": [{"path": "input.txt", "source": "files/input.txt"}],
                    "checks": [
                        {"kind": "file_json", "path": "output.json", "expected": "{\"ok\":true}"},
                        {"kind": "python", "script": {"path": "validator.py", "source": "validator.py"}}
                    ]
                }]
            }))
            .expect("template JSON"),
        )
        .expect("template file");
        let service = BenchmarkService::new(
            BenchmarkRepository::new(database.clone()),
            storage.clone(),
            verifier(),
        );
        let tag = service.create_tag("Imported", "Folder").await.expect("tag");

        let preview = service
            .preview_import(source.clone())
            .await
            .expect("preview");
        assert_eq!(preview.name, "Imported suite");
        assert_eq!(preview.file_count, 2);
        assert!(preview.issues.is_empty());
        let draft = service
            .import_folder(source.clone(), &tag.id)
            .await
            .expect("import");
        assert_eq!(draft.document.tag_id, Some(tag.id));
        assert_eq!(draft.document.cases[0].input_files.len(), 1);
        let input = &draft.document.cases[0].input_files[0];
        assert_eq!(input.path, "input.txt");
        assert_eq!(
            std::fs::read_to_string(storage.join("benchmark-assets").join(&input.asset_id))
                .expect("managed input"),
            "fixture input"
        );
        let asset = service
            .import_asset(source.join("files/input.txt"), "copy.txt")
            .await
            .expect("single file import");
        let asset_preview = service
            .asset_preview(&asset.asset_id)
            .await
            .expect("asset preview");
        assert_eq!(asset_preview.text.as_deref(), Some("fixture input"));
        let edited = service
            .save_text_asset("copy.txt", "edited fixture")
            .await
            .expect("edited asset");
        assert_ne!(edited.asset_id, asset.asset_id);
        assert_eq!(
            service
                .asset_preview(&edited.asset_id)
                .await
                .expect("edited preview")
                .text
                .as_deref(),
            Some("edited fixture")
        );

        database.close().await.expect("database should close");
        std::fs::remove_dir_all(root).expect("temporary import should be removed");
    });
}
