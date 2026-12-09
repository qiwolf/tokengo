//! Offline migration must finish before background writers start.
use tokengo_server::db;
#[test]
fn migrate_only_preserves_business_rows_and_never_initializes_runtime_services() {
    let dir=std::env::temp_dir().join(format!("tokengo-migrate-only-{}",uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let path=dir.join("db");
    {
        let c=rusqlite::Connection::open(&path).unwrap();
        c.execute_batch("CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY,applied_at TEXT NOT NULL DEFAULT(datetime('now')))").unwrap();
        for (version,sql) in db::schema::MIGRATIONS.iter().filter(|(v,_)|*v<=44) {
            c.execute_batch(sql).unwrap();
            c.execute("INSERT INTO schema_migrations(version,applied_at) VALUES(?1,'preserved')",[version]).unwrap();
        }
        c.execute_batch("INSERT INTO requests(id,ts_ms,endpoint,model,status,error) VALUES(1,1,'chat','m','running','keep unchanged'); INSERT INTO model_invocations VALUES(1,'Model-A'),(1,'model_a'),(2,'Model-A'); INSERT INTO settings VALUES('migration-test-sentinel','unchanged');").unwrap();
    }
    for _ in 0..2 {
        let output=std::process::Command::new(env!("CARGO_BIN_EXE_tokengo-server"))
            .arg("--migrate-only").env_clear()
            .env("TOKENGO_DB",&path).env("TOKENGO_LISTEN","invalid-no-listener")
            .env("TOKENGO_MASTER_KEY_FILE",dir.join("must-not-create-key"))
            .env("TOKENGO_LOG_DIR",dir.join("must-not-create-log"))
            .output().unwrap();
        assert!(output.status.success(),"{}",String::from_utf8_lossy(&output.stderr));
        let result:serde_json::Value=serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(result["mode"],"migrate-only");assert_eq!(result["schema_version"],52);
    }
    let c=rusqlite::Connection::open(&path).unwrap();
    assert_eq!(c.query_row("SELECT status||':'||error FROM requests WHERE id=1",[],|r|r.get::<_,String>(0)).unwrap(),"running:keep unchanged");
    assert_eq!(c.query_row("SELECT COUNT(*) FROM schema_migrations WHERE version<=44 AND applied_at='preserved'",[],|r|r.get::<_,i64>(0)).unwrap(),44);
    assert_eq!(c.query_row("SELECT value FROM settings WHERE key='migration-test-sentinel'",[],|r|r.get::<_,String>(0)).unwrap(),"unchanged");
    assert_eq!(c.query_row("SELECT total_calls FROM model_invocation_totals WHERE model_name='model a'",[],|r|r.get::<_,i64>(0)).unwrap(),2);
    assert!(!dir.join("must-not-create-key").exists());assert!(!dir.join("must-not-create-log").exists());
    drop(c);std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn key_model_edit_migration_keeps_ambiguous_and_delegated_keys_restricted() {
    use db::identity::{self, Policy};

    let c = rusqlite::Connection::open_in_memory().unwrap();
    c.execute_batch("CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY,applied_at TEXT NOT NULL DEFAULT(datetime('now')))").unwrap();
    for (version, sql) in db::schema::MIGRATIONS.iter().filter(|(version, _)| *version <= 51) {
        c.execute_batch(sql).unwrap();
        c.execute("INSERT INTO schema_migrations(version) VALUES(?1)", [version]).unwrap();
    }

    let owner = identity::create_user(&c, "Legacy owner", "user", &Policy::default()).unwrap();
    let policy = Policy { allowed_models: Some(vec!["a".into()]), ..Policy::default() };
    let create = |name, parent| identity::create_key(&c, owner.id, name, &policy, None, parent).unwrap().0.id;
    let self_created = create("self-created", None);
    let admin_touched = create("admin-touched", None);
    let admin_created = create("admin-created", None);
    let delegated = create("delegated", Some(self_created));
    let unknown = create("unknown", None);

    for id in [self_created, admin_touched, delegated] {
        identity::audit(&c, None, "account.key_create", "gateway_key", id, serde_json::json!({})).unwrap();
    }
    identity::audit(&c, None, "key.update", "key", admin_touched, serde_json::json!({"enabled":true})).unwrap();
    identity::audit(&c, None, "key.create", "key", admin_created, serde_json::json!({})).unwrap();

    db::migrate(&c).unwrap();
    db::migrate(&c).unwrap();
    let can_expand = |id| c.query_row(
        "SELECT owner_model_editable FROM gateway_keys WHERE id=?1", [id], |r| r.get::<_, bool>(0),
    ).unwrap();
    assert!(can_expand(self_created));
    for id in [self_created, admin_touched, admin_created, delegated, unknown] {
        assert_eq!(identity::key(&c, id).unwrap().unwrap().policy.allowed_models, policy.allowed_models);
        assert_eq!(can_expand(id), id == self_created);
    }
    // An admin write from a rolled-back server still lacks model-change metadata.
    identity::audit(&c, None, "key.update", "key", self_created, serde_json::json!({"enabled":true})).unwrap();
    assert!(!can_expand(self_created));
}
