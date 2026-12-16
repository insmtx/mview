//! 阶段二闭环测试：100 会话一致性、Profile 一致性检查、会话/模板导入导出。

use std::sync::Arc;

use mview_application::commands::{CreateSessionCommand, SessionQuery};
use mview_application::ports::{
    GroupRepository, OperationLogRepository, ProfileRepository, RuntimeQuery, RuntimeRepository,
    SessionRepository, TemplateRepository,
};
use mview_application::services::profile_service::{ProfileService, ProfileServiceImpl};
use mview_application::services::session_service::{SessionService, SessionServiceImpl};
use mview_application::services::template_service::{TemplateService, TemplateServiceImpl};
use mview_infrastructure::database::{
    Db, SqliteGroupRepository, SqliteOperationLogRepository, SqliteProfileRepository,
    SqliteRuntimeQuery, SqliteRuntimeRepository, SqliteSessionRepository, SqliteTemplateRepository,
};
use mview_infrastructure::filesystem::{AppPaths, FileSystemProfileFs};
use uuid::Uuid;

struct Fixture {
    root: std::path::PathBuf,
    paths: AppPaths,
    sessions: Arc<dyn SessionService>,
    profiles: Arc<dyn ProfileService>,
    templates: Arc<dyn TemplateService>,
    session_repo: Arc<dyn SessionRepository>,
    profile_repo: Arc<dyn ProfileRepository>,
    _group_repo: Arc<dyn GroupRepository>,
    _template_repo: Arc<dyn TemplateRepository>,
    _logs: Arc<dyn OperationLogRepository>,
    _runtime_query: Arc<dyn RuntimeQuery>,
    _runtime_repo: Arc<dyn RuntimeRepository>,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn setup(name: &str) -> Fixture {
    let root = std::env::temp_dir().join(format!("mview-stage2-{name}-{}", Uuid::new_v4()));
    let paths = AppPaths::new(root.clone());
    paths.ensure_layout().unwrap();
    let db = Db::open_in_memory().unwrap();
    let session_repo: Arc<dyn SessionRepository> =
        Arc::new(SqliteSessionRepository::new(db.clone()));
    let group_repo: Arc<dyn GroupRepository> = Arc::new(SqliteGroupRepository::new(db.clone()));
    let profile_repo: Arc<dyn ProfileRepository> =
        Arc::new(SqliteProfileRepository::new(db.clone()));
    let template_repo: Arc<dyn TemplateRepository> =
        Arc::new(SqliteTemplateRepository::new(db.clone()));
    let log_repo: Arc<dyn OperationLogRepository> =
        Arc::new(SqliteOperationLogRepository::new(db.clone()));
    let runtime_query: Arc<dyn RuntimeQuery> = Arc::new(SqliteRuntimeQuery::new(db.clone()));
    let runtime_repo: Arc<dyn RuntimeRepository> =
        Arc::new(SqliteRuntimeRepository::new(db.clone()));

    let profile_fs = Arc::new(FileSystemProfileFs::new(paths.clone()));
    let profile_service: Arc<dyn ProfileService> = Arc::new(ProfileServiceImpl::new(
        profile_repo.clone(),
        profile_fs,
        runtime_query.clone(),
    ));
    let session_service: Arc<dyn SessionService> = Arc::new(SessionServiceImpl::new(
        session_repo.clone(),
        group_repo.clone(),
        template_repo.clone(),
        profile_service.clone(),
        runtime_query.clone(),
        log_repo.clone(),
    ));
    let template_service: Arc<dyn TemplateService> = Arc::new(TemplateServiceImpl::new(
        template_repo.clone(),
        session_service.clone(),
    ));

    Fixture {
        root,
        paths,
        sessions: session_service,
        profiles: profile_service,
        templates: template_service,
        session_repo,
        profile_repo,
        _group_repo: group_repo,
        _template_repo: template_repo,
        _logs: log_repo,
        _runtime_query: runtime_query,
        _runtime_repo: runtime_repo,
    }
}

#[tokio::test]
async fn hundred_sessions_metadata_and_directories_are_consistent() {
    let fixture = setup("hundred");

    for index in 0..100 {
        fixture
            .sessions
            .create(CreateSessionCommand {
                name: format!("会话 {index}"),
                note: String::new(),
                start_url: "https://example.com".to_string(),
                tags: vec![format!("tag-{}", index % 5)],
                ..Default::default()
            })
            .await
            .unwrap();
    }

    let all = fixture
        .sessions
        .list(SessionQuery::default())
        .await
        .unwrap();
    assert_eq!(all.len(), 100);
    assert_eq!(
        fixture
            .session_repo
            .list(&SessionQuery::default())
            .await
            .unwrap()
            .len(),
        100
    );
    assert_eq!(fixture.profile_repo.list().await.unwrap().len(), 100);

    let report = fixture.profiles.check_consistency().await.unwrap();
    assert_eq!(report.profile_count, 100);
    assert_eq!(report.directory_count, 100);
    assert!(
        report.issues.is_empty(),
        "unexpected issues: {:?}",
        report.issues
    );

    // 关键字/标签过滤可用。
    let filtered = fixture
        .sessions
        .list(SessionQuery {
            keyword: Some("会话 42".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(filtered.len(), 1);
    let by_tag = fixture
        .sessions
        .list(SessionQuery {
            tag: Some("tag-1".to_string()),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(by_tag.len(), 20);

    // 缺少目录与孤立目录能被一致性检查识别。
    let victim = &all[0];
    std::fs::remove_dir_all(fixture.paths.profile_dir(&victim.profile_id).unwrap()).unwrap();
    let orphan = fixture.paths.profiles_dir().join("orphan-profile");
    std::fs::create_dir_all(&orphan).unwrap();
    let report = fixture.profiles.check_consistency().await.unwrap();
    assert!(report
        .issues
        .iter()
        .any(|issue| issue.kind == "missing_directory"
            && issue.profile_id.as_deref() == Some(victim.profile_id.as_str())));
    assert!(report
        .issues
        .iter()
        .any(|issue| issue.kind == "orphan_directory"));

    // 删除一个会话且清理 Profile 目录后，目录与元数据数量保持同步。
    fixture
        .sessions
        .delete(
            &filtered[0].id,
            mview_application::commands::DeleteSessionOptions {
                remove_profile_directory: true,
                confirmed: true,
            },
        )
        .await
        .unwrap();
    assert_eq!(fixture.profile_repo.list().await.unwrap().len(), 99);
    assert!(!fixture
        .paths
        .profile_dir(&filtered[0].profile_id)
        .unwrap()
        .exists());
}

#[tokio::test]
async fn session_config_export_import_roundtrip() {
    let fixture = setup("session-export");
    let created = fixture
        .sessions
        .create(CreateSessionCommand {
            name: "导出源".to_string(),
            note: "备注".to_string(),
            start_url: "https://example.com/a".to_string(),
            tags: vec!["alpha".into(), "beta".into()],
            ua_override: Some("UA-Test".into()),
            ..Default::default()
        })
        .await
        .unwrap();

    let json = fixture.sessions.export_session(&created.id).await.unwrap();
    assert!(json.contains("\"schemaVersion\": 1"));
    assert!(!json.to_lowercase().contains("cookie"));

    let imported = fixture.sessions.import_session(&json).await.unwrap();
    assert_ne!(imported.id, created.id);
    assert_ne!(imported.profile_id, created.profile_id);
    assert_eq!(imported.name, "导出源");
    assert_eq!(imported.start_url, "https://example.com/a");
    assert_eq!(imported.tags, vec!["alpha", "beta"]);
    assert_eq!(imported.ua_override.as_deref(), Some("UA-Test"));

    // 未知字段忽略。
    let compat = r#"{
        "schemaVersion": 1,
        "name": "兼容会话",
        "futureField": {"x": 1},
        "tags": ["x"]
    }"#;
    let compat_session = fixture.sessions.import_session(compat).await.unwrap();
    assert_eq!(compat_session.name, "兼容会话");

    // 过新版本拒绝。
    let too_new = r#"{"schemaVersion": 99, "name": "future"}"#;
    let err = fixture.sessions.import_session(too_new).await.unwrap_err();
    assert_eq!(err.code, "VALIDATION_INVALID");
}

#[tokio::test]
async fn template_export_import_and_instantiate_flow() {
    let fixture = setup("template");
    let template = fixture
        .templates
        .save(mview_application::commands::SaveTemplateCommand {
            id: None,
            name: "模板 A".to_string(),
            description: Some("描述".to_string()),
            proxy_id: None,
            extension_ids: vec![],
            launch_config: mview_domain::template::LaunchConfig {
                window_width: Some(1280),
                window_height: Some(800),
                start_url: Some("https://example.com".to_string()),
                extra_args: vec!["--lang=zh-CN".to_string()],
            },
            tags: vec!["默认".to_string()],
        })
        .await
        .unwrap();

    let exported = fixture
        .templates
        .export_template(&template.id)
        .await
        .unwrap();
    assert!(exported.contains("\"schemaVersion\""));
    assert!(!exported.to_lowercase().contains("cookie"));

    // 未知字段忽略且无 ID 冲突时保留 ID；冲突时生成新 ID。
    let mut value: serde_json::Value = serde_json::from_str(&exported).unwrap();
    value["unknownFutureField"] = serde_json::json!({"a": 1});
    let imported = fixture
        .templates
        .import_template(&value.to_string())
        .await
        .unwrap();
    assert_ne!(imported.id, template.id);
    assert_eq!(imported.name, "模板 A");

    // 版本过新拒绝。
    let mut too_new: serde_json::Value = serde_json::from_str(&exported).unwrap();
    too_new["schemaVersion"] = serde_json::json!(999);
    let err = fixture
        .templates
        .import_template(&too_new.to_string())
        .await
        .unwrap_err();
    assert_eq!(err.code, "TEMPLATE_SCHEMA_TOO_NEW");

    // 实例化生成会话并复用模板配置。
    let session = fixture
        .templates
        .instantiate(&template.id, "实例会话")
        .await
        .unwrap();
    assert_eq!(session.name, "实例会话");
    assert_eq!(session.template_id.as_deref(), Some(template.id.as_str()));
    assert_eq!(session.start_url, "https://example.com");
    assert_eq!(session.tags, vec!["默认"]);
}
