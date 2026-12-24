use axum::{
    body::Body,
    http::{HeaderMap, Request, StatusCode},
};
use serde_json::{Value, json};
use tokengo_server::{AppState, Config, SharedState, app, db};
use tower::ServiceExt;
const PASSWORD: &str = "legacy-password";

#[tokio::test]
async fn admin_key_list_includes_exact_owner_budgets_without_extra_requests() {
    let f = Fixture::new();
    let c = f.state.conn();
    let policy = db::identity::Policy::default();
    let owner = db::identity::create_user(&c, "Budget owner", "user", &policy).unwrap();
    let other = db::identity::create_user(&c, "Other budget owner", "user", &policy).unwrap();
    let mut ids = Vec::new();
    for name in ["zero", "unlimited", "unconfigured", "deleted"] {
        ids.push(db::identity::create_key(&c, owner.id, name, &policy, None, None).unwrap().0.id);
    }
    let foreign = db::identity::create_key(&c, other.id, "foreign", &policy, None, None).unwrap().0.id;
    for (id, limit, spent, reserved, frozen) in [
        (ids[0], Some(0i64), 17, 3, true),
        (ids[1], None, 23, 5, false),
        (ids[3], Some(456), 0, 0, false),
        (foreign, Some(999), 0, 0, false),
    ] {
        c.execute("INSERT INTO billing_budgets(scope,scope_id,limit_micro,spent_micro,reserved_micro,frozen) VALUES('key',?1,?2,?3,?4,?5)",rusqlite::params![id,limit,spent,reserved,frozen]).unwrap();
    }
    c.execute("UPDATE gateway_keys SET enabled=0 WHERE id=?1", [ids[1]]).unwrap();
    c.execute("INSERT INTO settings(key,value) VALUES(?1,'1')", [format!("deleted_key:{}", ids[3])]).unwrap();
    drop(c);
    let (status, response, _) = f.admin("GET", &format!("/api/users/{}/keys", owner.id), json!(null)).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let keys = response["keys"].as_array().unwrap();
    assert_eq!(keys.len(), 3);
    for key in keys {
        assert!(ids[..3].contains(&key["id"].as_i64().unwrap()));
        assert!(key.get("secret").is_none() && key.get("key_hash").is_none());
        assert!(key.get("budget").is_some());
    }
    let budget = |id| &keys.iter().find(|key| key["id"] == id).unwrap()["budget"];
    assert_eq!(budget(ids[0]), &json!({"currency":"CNY","scope":"key","scope_id":ids[0],"limit_micro":0,"spent_micro":17,"reserved_micro":3,"frozen":true}));
    assert_eq!(budget(ids[1]), &json!({"currency":"CNY","scope":"key","scope_id":ids[1],"limit_micro":null,"spent_micro":23,"reserved_micro":5,"frozen":false}));
    assert_eq!(keys.iter().find(|key|key["id"]==ids[1]).unwrap()["enabled"],false);
    assert!(budget(ids[2]).is_null());
    assert_eq!(db::billing::budgets(&f.state.conn(), Some("key"), Some(ids[0])).unwrap()[0].spent_micro, 17);
}
#[derive(Clone)]
struct Fixture {
    state: SharedState,
    legacy: String,
}
impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!("tokengo-managed-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let cfg = Config {
            db_path: dir.join("db"),
            master_key_path: dir.join("master").to_string_lossy().into_owned(),
            ..Config::default()
        };
        let state = AppState::init(cfg.clone()).unwrap();
        db::sessions::set_panel_password(&state.conn(), PASSWORD).unwrap();
        let legacy = db::sessions::create_session(&state.conn(), None).unwrap();
        Self { state, legacy }
    }
    async fn req(
        &self,
        method: &str,
        path: &str,
        cookie: Option<&str>,
        bearer: Option<&str>,
        csrf: bool,
        origin: Option<&str>,
        body: Value,
    ) -> (StatusCode, Value, HeaderMap) {
        let mut b = Request::builder()
            .method(method)
            .uri(path)
            .header("host", "localhost")
            .header("content-type", "application/json");
        if let Some(c) = cookie {
            b = b.header("cookie", c)
        }
        if let Some(t) = bearer {
            b = b.header("authorization", format!("Bearer {t}"))
        }
        if csrf {
            b = b.header("x-tokengo-panel", "1")
        }
        if let Some(o) = origin {
            b = b.header("origin", o)
        }
        let r = app(self.state.clone())
            .oneshot(b.body(Body::from(body.to_string())).unwrap())
            .await
            .unwrap();
        let status = r.status();
        let headers = r.headers().clone();
        let bytes = axum::body::to_bytes(r.into_body(), 1 << 20).await.unwrap();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
            headers,
        )
    }
    async fn admin(&self, method: &str, path: &str, body: Value) -> (StatusCode, Value, HeaderMap) {
        self.req(method, path, None, Some(&self.legacy), false, None, body)
            .await
    }
    async fn login(&self, username: &str, password: &str) -> (Value, String) {
        let (s, v, h) = self
            .req(
                "POST",
                "/api/account/login",
                None,
                None,
                true,
                Some("http://localhost"),
                json!({"username":username,"password":password}),
            )
            .await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let raw = h.get("set-cookie").unwrap().to_str().unwrap();
        assert!(raw.contains("HttpOnly") && raw.contains("SameSite=Lax") && raw.contains("Path=/"));
        assert!(v.get("token").is_none());
        (v, raw.split(';').next().unwrap().to_owned())
    }
    fn user(&self, name: &str) -> i64 {
        db::identity::create_user(
            &self.state.conn(),
            name,
            "admin",
            &db::identity::Policy {
                admin_access: true,
                ..Default::default()
            },
        )
        .unwrap()
        .id
    }
}
#[tokio::test]
async fn unified_creation_is_atomic_and_login_and_self_service_work() {
    let f = Fixture::new();
    let policy = json!({"allowed_models":["allowed"],"allowed_channels":[2],"allow_paid":false,"rpm":20,"tpm":1000,"max_concurrent":2});
    let (s,v,_)=f.admin("POST","/api/managed-users",json!({"username":"alice","display_name":"Alice","password":PASSWORD,"policy":policy,"limit_micro":12000})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["user"]["id"].as_i64().unwrap();
    assert_eq!(v["user"]["accounts"].as_array().unwrap().len(), 1);
    assert!(v["user"]["budget"].is_null());
    assert_eq!(v["user"]["budget_enforcement"], false);
    let (_, cookie) = f.login("alice", PASSWORD).await;
    let (s, v, h) = f
        .req(
            "POST",
            "/api/account/keys",
            Some(&cookie),
            None,
            true,
            None,
            json!({"name":"phone"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(h["cache-control"], "no-store");
    let secret = v["secret"].as_str().unwrap();
    let auth = f
        .state
        .authenticate_context(secret.to_owned())
        .await
        .unwrap();
    assert_eq!(auth.user_id, id);
    assert!(!auth.effective_policy().admin_access);
    assert_eq!(
        auth.effective_policy().allowed_models,
        Some(vec!["allowed".to_string()])
    );
    let (s, listed, _) = f
        .req(
            "GET",
            "/api/account/keys",
            Some(&cookie),
            None,
            false,
            None,
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{listed}");
    assert!(listed["keys"][0].get("secret").is_none());
    assert!(listed["budget"].is_null());
    assert_eq!(listed["budget_enforcement"], false);
    let before_users = db::identity::users(&f.state.conn()).unwrap().len();
    let before_accounts = db::accounts::accounts(&f.state.conn()).unwrap().len();
    let (s, _, _) = f
        .admin(
            "POST",
            "/api/managed-users",
            json!({"username":"alice","display_name":"Duplicate","password":PASSWORD}),
        )
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(
        db::identity::users(&f.state.conn()).unwrap().len(),
        before_users
    );
    assert_eq!(
        db::accounts::accounts(&f.state.conn()).unwrap().len(),
        before_accounts
    );
}

#[tokio::test]
async fn self_service_enforces_csrf_scope_and_account_rate_limits() {
    let f = Fixture::new();
    for name in ["alice", "bob"] {
        let (s,v,_)=f.admin("POST","/api/managed-users",json!({"username":name,"display_name":name,"password":PASSWORD,"policy":{"allowed_models":["a"],"rpm":10}})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    let (_, a) = f.login("alice", PASSWORD).await;
    let (_, b) = f.login("bob", PASSWORD).await;
    assert_eq!(
        f.req(
            "POST",
            "/api/account/keys",
            Some(&a),
            None,
            false,
            None,
            json!({"name":"bad"})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    for policy in [
        json!({"admin_access":true}),
        json!({"allowed_models":["b"],"rpm":10}),
        json!({"allowed_models":["a"],"rpm":11}),
    ] {
        assert_eq!(
            f.req(
                "POST",
                "/api/account/keys",
                Some(&a),
                None,
                true,
                None,
                json!({"name":"bad","policy":policy})
            )
            .await
            .0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        f.req(
            "POST",
            "/api/account/keys",
            Some(&a),
            None,
            true,
            None,
            json!({"name":"bad","user_id":1})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (s, v, _) = f
        .req(
            "POST",
            "/api/account/keys",
            Some(&a),
            None,
            true,
            None,
            json!({"name":"own"}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let id = v["key"]["id"].as_i64().unwrap();
    let path = format!("/api/account/keys/{id}");
    let secret = v["secret"].as_str().unwrap();
    assert_eq!(
        f.req("DELETE", &path, Some(&b), None, true, None, json!({}))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        f.req(
            "PATCH",
            &path,
            Some(&b),
            None,
            true,
            None,
            json!({"name":"stolen"})
        )
        .await
        .0,
        StatusCode::NOT_FOUND
    );
    let (s, v, _) = f
        .req(
            "PATCH",
            &path,
            Some(&a),
            None,
            true,
            None,
            json!({"policy":{"allowed_models":["a"],"rpm":5}}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(
        f.req(
            "PATCH",
            &path,
            Some(&a),
            None,
            true,
            None,
            json!({"policy":{"allowed_models":["a"],"rpm":11}})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        f.req(
            "PATCH",
            &path,
            Some(&a),
            None,
            true,
            None,
            json!({"enabled":false})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert!(
        f.state
            .authenticate_context(secret.to_owned())
            .await
            .is_none()
    );
    assert_eq!(
        f.req(
            "PATCH",
            &path,
            Some(&a),
            None,
            true,
            None,
            json!({"enabled":true})
        )
        .await
        .0,
        StatusCode::OK
    );
    assert_eq!(
        f.req("DELETE", &path, Some(&a), None, true, None, json!({}))
            .await
            .0,
        StatusCode::OK
    );
    assert_eq!(
        f.req(
            "GET",
            "/api/managed-users",
            Some(&a),
            None,
            false,
            None,
            json!({})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
    let (_, root) = f.login("admin", PASSWORD).await;
    assert_eq!(
        f.req(
            "POST",
            "/api/account/keys",
            Some(&root),
            None,
            true,
            None,
            json!({"name":"root"})
        )
        .await
        .0,
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn existing_identity_gains_login_without_rewriting_keys_and_root_stays_separate() {
    let f = Fixture::new();
    let id = f.user("existing");
    let (key, secret) =
        db::identity::create_key(&f.state.conn(), id, "old", &Default::default(), None, None)
            .unwrap();
    let (s, v, _) = f.admin("GET", "/api/managed-users", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["root_accounts"][0]["user_id"], Value::Null);
    let row = v["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap();
    assert!(row["accounts"].as_array().unwrap().is_empty());
    let path = format!("/api/managed-users/{id}/login-credential");
    let (s, v, _) = f
        .admin(
            "POST",
            &path,
            json!({"username":"existing","password":PASSWORD}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["user"]["id"], id);
    assert_eq!(
        f.admin(
            "POST",
            &path,
            json!({"username":"duplicate","password":PASSWORD})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (_, cookie) = f.login("existing", PASSWORD).await;
    let (s, v, _) = f
        .req(
            "GET",
            "/api/account/keys",
            Some(&cookie),
            None,
            false,
            None,
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["policy"]["admin_access"], false);
    assert_eq!(
        f.state
            .authenticate_context(secret.clone())
            .await
            .unwrap()
            .key_id,
        key.id
    );
    let original = db::identity::key(&f.state.conn(), key.id).unwrap().unwrap();
    assert_eq!(original.user_id, id);
    assert!(original.parent_key_id.is_none());
    let (s, v, _) = f
        .admin(
            "PATCH",
            &format!("/api/managed-users/{id}"),
            json!({"enabled":false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(f.state.authenticate_context(secret.clone()).await.is_none());
    assert_eq!(
        f.req(
            "POST",
            "/api/account/keys",
            Some(&cookie),
            None,
            true,
            None,
            json!({"name":"after-disable"})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    assert!(
        db::identity::key(&f.state.conn(), key.id)
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn legacy_budget_fields_are_ignored_without_mutating_historical_budgets() {
    let f = Fixture::new();
    let (status, value, _) = f.admin("POST", "/api/managed-users", json!({
        "username":"budgeted", "display_name":"Budget", "password":PASSWORD,
        "limit_micro":-1
    })).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let user = value["user"]["id"].as_i64().unwrap();
    assert!(value["user"]["budget"].is_null());
    assert_eq!(value["user"]["budget_enforcement"], false);
    let (_, cookie) = f.login("budgeted", PASSWORD).await;
    let parent = db::identity::create_key(&f.state.conn(), user, "parent", &Default::default(), None, None).unwrap().0;
    let child = db::identity::create_key(&f.state.conn(), user, "child", &Default::default(), None, Some(parent.id)).unwrap().0;
    {
        let c = f.state.conn();
        for (scope, id) in [("user", user), ("key", parent.id), ("key", child.id)] {
            c.execute("INSERT INTO billing_budgets(scope,scope_id,limit_micro,spent_micro,reserved_micro,frozen) VALUES(?1,?2,0,20,30,1)", rusqlite::params![scope,id]).unwrap();
        }
    }
    let snapshot = || {
        let c = f.state.conn();
        let rows = c.prepare("SELECT scope,scope_id,limit_micro,spent_micro,reserved_micro,frozen,currency FROM billing_budgets ORDER BY scope,scope_id,currency").unwrap()
            .query_map([], |r| Ok((r.get::<_,String>(0)?,r.get::<_,i64>(1)?,r.get::<_,Option<i64>>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?,r.get::<_,bool>(5)?,r.get::<_,String>(6)?))).unwrap()
            .collect::<rusqlite::Result<Vec<_>>>().unwrap();
        let audits = c.query_row("SELECT count(*) FROM billing_audit", [], |r| r.get::<_,i64>(0)).unwrap();
        (rows, audits)
    };
    let before = snapshot();
    for (index, limit) in [Value::Null, json!(0), json!(-1), json!(999999), json!("obsolete"), json!({"disabled":true})].into_iter().enumerate() {
        let (status, value, _) = f.req("POST", "/api/account/keys", Some(&cookie), None, true, None,
            json!({"name":format!("legacy-{index}"),"limit_micro":limit})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert!(value["key"]["budget"].is_null());
        assert_eq!(value["key"]["budget_enforcement"], false);
        let (status, value, _) = f.req("PATCH", &format!("/api/account/keys/{}",child.id), Some(&cookie), None, true, None,
            json!({"name":format!("renamed-{index}"),"limit_micro":limit})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert_eq!(value["key"]["budget"]["spent_micro"], 20);
        assert_eq!(value["key"]["budget"]["reserved_micro"], 30);
        assert_eq!(value["key"]["budget_enforcement"], false);
        let (status, value, _) = f.admin("PATCH", &format!("/api/managed-users/{user}"),
            json!({"display_name":format!("Budget {index}"),"limit_micro":limit})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert_eq!(value["user"]["budget_enforcement"], false);
        assert_eq!(snapshot(), before, "legacy fields must not write or reset historical budgets/audits");
    }
    let (status, value, _) = f.req("POST", "/api/account/keys", Some(&cookie), None, true, None,
        json!({"name":"no-budget-field"})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert!(value["key"]["budget"].is_null(), "owner budget must not be inherited into a new key");
    assert_eq!(snapshot(), before);
}

#[tokio::test]
async fn concurrent_creation_obeys_active_key_cap_without_deleting_legacy_keys() {
    let f = Fixture::new();
    let (s, v, _) = f
        .admin(
            "POST",
            "/api/managed-users",
            json!({"username":"manykeys","display_name":"Many","password":PASSWORD}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let user = v["user"]["id"].as_i64().unwrap();
    let (_, cookie) = f.login("manykeys", PASSWORD).await;
    for i in 0..31 {
        db::identity::create_key(
            &f.state.conn(),
            user,
            &format!("existing-{i}"),
            &Default::default(),
            None,
            None,
        )
        .unwrap();
    }
    let futures = (0..4).map(|i| {
        let f = f.clone();
        let cookie = cookie.clone();
        async move {
            f.req(
                "POST",
                "/api/account/keys",
                Some(&cookie),
                None,
                true,
                None,
                json!({"name":format!("parallel-{i}")}),
            )
            .await
            .0
        }
    });
    let results = futures_util::future::join_all(futures).await;
    assert_eq!(results.iter().filter(|s| **s == StatusCode::OK).count(), 1);
    assert_eq!(db::identity::keys(&f.state.conn(), user).unwrap().len(), 32);
    // Imported accounts may have more than the current cap; metadata reads preserve all of them.
    db::identity::create_key(
        &f.state.conn(),
        user,
        "legacy-extra",
        &Default::default(),
        None,
        None,
    )
    .unwrap();
    let (s, v, _) = f
        .req(
            "GET",
            "/api/account/keys",
            Some(&cookie),
            None,
            false,
            None,
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["keys"].as_array().unwrap().len(), 33);
    assert_eq!(
        f.req(
            "POST",
            "/api/account/keys",
            Some(&cookie),
            None,
            true,
            None,
            json!({"name":"blocked"})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn credential_updates_revoke_sessions_keep_identity_and_legacy_duplicate_links() {
    let f = Fixture::new();
    let (s, v, _) = f
        .admin(
            "POST",
            "/api/managed-users",
            json!({"username":"rename","display_name":"Before","password":PASSWORD}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let user = v["user"]["id"].as_i64().unwrap();
    let account = v["user"]["accounts"][0]["id"].as_i64().unwrap();
    let (_, cookie) = f.login("rename", PASSWORD).await;
    let (s, v, _) = f
        .admin(
            "PATCH",
            &format!("/api/managed-users/{user}"),
            json!({"display_name":"After","password":"another-safe-password-123","limit_micro":0}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["user"]["accounts"][0]["display_name"], "After");
    assert_eq!(v["user"]["accounts"][0]["id"], account);
    assert!(v["user"]["budget"].is_null());
    assert_eq!(v["user"]["budget_enforcement"], false);
    assert_eq!(
        f.req(
            "GET",
            "/api/account/keys",
            Some(&cookie),
            None,
            false,
            None,
            json!({})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
    f.login("rename", "another-safe-password-123").await;
    let hash = db::sessions::hash_password(PASSWORD).unwrap();
    db::accounts::create(&f.state.conn(), "oldshared", "Shared", user, &hash).unwrap();
    let (s, v, _) = f.admin("GET", "/api/managed-users", json!({})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let row = v["users"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == user)
        .unwrap();
    assert_eq!(row["accounts"].as_array().unwrap().len(), 2);
    assert_eq!(
        f.admin(
            "PATCH",
            &format!("/api/managed-users/{user}"),
            json!({"password":PASSWORD})
        )
        .await
        .0,
        StatusCode::BAD_REQUEST
    );
    let (s, v, _) = f
        .admin(
            "PATCH",
            &format!("/api/managed-users/{user}"),
            json!({"enabled":false}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert!(
        v["user"]["accounts"]
            .as_array()
            .unwrap()
            .iter()
            .all(|a| a["enabled"] == false)
    );
}

#[tokio::test]
async fn self_service_catalog_is_authorized_visible_and_contains_no_connection_secrets() {
    let f = Fixture::new();
    for (name, model) in [
        ("first", "allowed"),
        ("second", "foreign"),
        ("compat", "old-hidden"),
    ] {
        let (s,v,_)=f.admin("POST","/api/channels",json!({"name":name,"base_url":"http://127.0.0.1:1/v1","key":"never-expose-test-secret","models":[{"model":model}]})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    db::model_routes::set_visible(&f.state.conn(), "old-hidden", false).unwrap();
    let (s,v,_)=f.admin("POST","/api/managed-users",json!({"username":"catalog","display_name":"Catalog","password":PASSWORD,"policy":{"allowed_models":["allowed","old-hidden"]}})).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, cookie) = f.login("catalog", PASSWORD).await;
    let (s, v, _) = f
        .req(
            "GET",
            "/api/account/keys",
            Some(&cookie),
            None,
            false,
            None,
            json!({}),
        )
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["models"], json!(["allowed"]));
    assert!(!v.to_string().contains("never-expose-test-secret"));
    assert!(!v.to_string().contains("127.0.0.1"));
    assert_eq!(
        v["policy"]["allowed_models"],
        json!(["allowed", "old-hidden"])
    );
    assert_eq!(
        f.state
            .conn()
            .query_row("SELECT count(*) FROM billing_ledger", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn busy_hashing_or_revoked_root_cannot_leave_half_created_users() {
    let f = Fixture::new();
    let permits = f
        .state
        .auth_slots
        .clone()
        .acquire_many_owned(2)
        .await
        .unwrap();
    // A busy hashing pool rejects without changing either identity table.
    let before = db::identity::users(&f.state.conn()).unwrap().len();
    let (s, _, _) = f
        .admin(
            "POST",
            "/api/managed-users",
            json!({"username":"blocked","display_name":"Blocked","password":PASSWORD}),
        )
        .await;
    assert_eq!(s, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(db::identity::users(&f.state.conn()).unwrap().len(), before);
    drop(permits);
    db::sessions::revoke_all(&f.state.conn()).unwrap();
    assert_eq!(
        f.admin(
            "POST",
            "/api/managed-users",
            json!({"username":"blocked","display_name":"Blocked","password":PASSWORD})
        )
        .await
        .0,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn delete_user_revokes_login_and_keys_retains_history_and_cannot_resurrect() {
    let f=Fixture::new();
    let(s,v,_)=f.admin("POST","/api/managed-users",json!({"username":"delete-me","display_name":"Delete Me","password":PASSWORD,"limit_micro":10000})).await;
    assert_eq!(s,StatusCode::OK,"{v}");let id=v["user"]["id"].as_i64().unwrap();
    let(_,cookie)=f.login("delete-me",PASSWORD).await;
    let(s,v,_)=f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"retained-key"})).await;
    assert_eq!(s,StatusCode::OK,"{v}");let key=v["key"]["id"].as_i64().unwrap();let secret=v["secret"].as_str().unwrap().to_owned();
    assert!(f.state.authenticate_context(secret.clone()).await.is_some());
    {
        let c=f.state.conn();c.execute("INSERT INTO requests(ts_ms,endpoint,model,status,user_id,key_id) VALUES(1,'/v1/chat/completions','m','success',?1,?2)",rusqlite::params![id,key]).unwrap();
        c.execute("INSERT INTO billing_ledger(attempt_id,user_id,key_id,request_id,channel_id,model,input_bound,output_bound,reserved_micro,debit_micro,status,created_ms) VALUES('kept',?1,?2,1,99,'m',0,0,0,7,'success',1)",rusqlite::params![id,key]).unwrap();
    }
    assert_eq!(f.req("DELETE",&format!("/api/managed-users/{id}"),Some(&cookie),None,true,None,json!(null)).await.0,StatusCode::FORBIDDEN);
    let(s,v,_)=f.admin("DELETE",&format!("/api/managed-users/{id}"),json!(null)).await;assert_eq!(s,StatusCode::OK,"{v}");assert_eq!(v["archived"],true);
    assert!(f.state.authenticate_context(secret).await.is_none());
    assert_eq!(f.req("GET","/api/account/keys",Some(&cookie),None,false,None,json!(null)).await.0,StatusCode::UNAUTHORIZED);
    assert_eq!(f.req("POST","/api/account/login",None,None,true,Some("http://localhost"),json!({"username":"delete-me","password":PASSWORD})).await.0,StatusCode::UNAUTHORIZED);
    let(s,v,_)=f.admin("GET","/api/managed-users",json!(null)).await;assert_eq!(s,StatusCode::OK);assert!(!v["users"].as_array().unwrap().iter().any(|u|u["id"]==id));
    assert_eq!(f.admin("PATCH",&format!("/api/managed-users/{id}"),json!({"enabled":true})).await.0,StatusCode::NOT_FOUND);
    assert_eq!(f.admin("DELETE","/api/managed-users/1",json!(null)).await.0,StatusCode::FORBIDDEN);
    let c=f.state.conn();
    assert_eq!(c.query_row("SELECT name FROM users WHERE id=?1",[id],|r|r.get::<_,String>(0)).unwrap(),"Delete Me");
    assert_eq!(c.query_row("SELECT debit_micro FROM billing_ledger WHERE user_id=?1",[id],|r|r.get::<_,i64>(0)).unwrap(),7);
    assert_eq!(c.query_row("SELECT COUNT(*) FROM requests WHERE user_id=?1",[id],|r|r.get::<_,i64>(0)).unwrap(),1);
    assert_eq!(c.query_row("SELECT COUNT(*) FROM gateway_keys WHERE id=?1 AND enabled=0 AND revoked_at IS NOT NULL",[key],|r|r.get::<_,i64>(0)).unwrap(),1);
}

#[tokio::test]
async fn delete_user_requires_csrf_and_rolls_back_unsettled_user() {
    let f=Fixture::new();let id=f.user("busy-user");
    let(_,root_cookie)=f.login("admin",PASSWORD).await;
    assert_eq!(f.req("DELETE",&format!("/api/managed-users/{id}"),Some(&root_cookie),None,false,None,json!(null)).await.0,StatusCode::FORBIDDEN);
    assert_eq!(f.req("DELETE",&format!("/api/managed-users/{id}"),Some(&root_cookie),None,true,Some("https://foreign.invalid"),json!(null)).await.0,StatusCode::FORBIDDEN);
    f.state.conn().execute("INSERT INTO requests(ts_ms,endpoint,model,status,user_id) VALUES(1,'/v1/chat/completions','m','running',?1)",[id]).unwrap();
    let(s,v,_)=f.admin("DELETE",&format!("/api/managed-users/{id}"),json!(null)).await;assert_eq!(s,StatusCode::CONFLICT,"{v}");
    assert!(db::identity::user(&f.state.conn(),id).unwrap().unwrap().enabled);
    assert!(!db::lifecycle::archived_user(&f.state.conn(),id).unwrap());
    assert_eq!(f.admin("DELETE","/api/managed-users/999999",json!(null)).await.0,StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn self_paused_key_can_resume_but_admin_disabled_expired_and_revoked_keys_cannot() {
    let f=Fixture::new();let(s,v,_)=f.admin("POST","/api/managed-users",json!({"username":"pause-owner","display_name":"Pause owner","password":PASSWORD})).await;assert_eq!(s,StatusCode::OK,"{v}");
    let user=v["user"]["id"].as_i64().unwrap();let(_,cookie)=f.login("pause-owner",PASSWORD).await;
    let(s,v,_)=f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"pause key"})).await;assert_eq!(s,StatusCode::OK,"{v}");let id=v["key"]["id"].as_i64().unwrap();let secret=v["secret"].as_str().unwrap().to_string();let path=format!("/api/account/keys/{id}");let admin_path=format!("/api/vkeys/{id}");
    let(s,v,_)=f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":false})).await;assert_eq!(s,StatusCode::OK,"{v}");assert_eq!(v["key"]["self_paused"],true);assert_eq!(v["key"]["can_enable"],true);assert!(f.state.authenticate_context(secret.clone()).await.is_none());
    // Metadata editing a paused key must retain the owner's ability to resume it.
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"name":"edited while paused"})).await.1["key"]["can_enable"],true);
    let(s,v,_)=f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await;assert_eq!(s,StatusCode::OK,"{v}");assert_eq!(v["key"]["enabled"],true);assert_eq!(v["key"]["self_paused"],false);assert!(f.state.authenticate_context(secret.clone()).await.is_some());
    f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":false})).await;
    // An explicit administrator pause clears even a pre-existing owner pause.
    assert_eq!(f.admin("PATCH",&admin_path,json!({"enabled":false})).await.0,StatusCode::OK);
    let(s,v,_)=f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":false})).await;assert_eq!(s,StatusCode::OK,"{v}");assert_eq!(v["key"]["can_enable"],false);assert_eq!(v["key"]["self_paused"],false);
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::FORBIDDEN);
    f.admin("PATCH",&admin_path,json!({"enabled":true})).await;f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":false})).await;
    f.admin("PATCH",&admin_path,json!({"expires_at":1})).await;
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::FORBIDDEN);
    f.admin("PATCH",&admin_path,json!({"expires_at":null,"enabled":true})).await;f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":false})).await;
    assert_eq!(f.req("DELETE",&path,Some(&cookie),None,true,None,json!({})).await.0,StatusCode::OK);
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::FORBIDDEN);
    assert!(db::settings::get(&f.state.conn(),&format!("self_paused_key:{id}")).unwrap().is_none());
    // User deletion removes owner-pause markers while keeping key/history IDs.
    let(_,v,_)=f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"deleted user key"})).await;let second=v["key"]["id"].as_i64().unwrap();
    f.req("PATCH",&format!("/api/account/keys/{second}"),Some(&cookie),None,true,None,json!({"enabled":false})).await;
    assert_eq!(f.admin("DELETE",&format!("/api/managed-users/{user}"),json!(null)).await.0,StatusCode::OK);
    assert!(db::settings::get(&f.state.conn(),&format!("self_paused_key:{second}")).unwrap().is_none());
}

#[tokio::test]
async fn resuming_self_paused_key_enforces_parent_and_active_key_capacity() {
    let f=Fixture::new();let(_,v,_)=f.admin("POST","/api/managed-users",json!({"username":"pause-parent","display_name":"Pause parent","password":PASSWORD})).await;let user=v["user"]["id"].as_i64().unwrap();let(_,cookie)=f.login("pause-parent",PASSWORD).await;
    let(parent,child)={let c=f.state.conn();let(parent,_)=db::identity::create_key(&c,user,"parent",&Default::default(),None,None).unwrap();let(child,_)=db::identity::create_key(&c,user,"child",&Default::default(),None,Some(parent.id)).unwrap();(parent.id,child.id)};
    let path=format!("/api/account/keys/{child}");f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":false})).await;
    f.admin("PATCH",&format!("/api/vkeys/{parent}"),json!({"enabled":false})).await;
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::FORBIDDEN);
    f.admin("PATCH",&format!("/api/vkeys/{parent}"),json!({"enabled":true})).await;
    {let c=f.state.conn();for i in 0..31 {db::identity::create_key(&c,user,&format!("capacity {i}"),&Default::default(),None,None).unwrap();}}
    let(s,v,_)=f.req("GET","/api/account/keys",Some(&cookie),None,false,None,json!(null)).await;assert_eq!(s,StatusCode::OK,"{v}");assert_eq!(v["keys"].as_array().unwrap().iter().find(|k|k["id"]==child).unwrap()["can_enable"],false);
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::BAD_REQUEST);
    let other=db::identity::keys(&f.state.conn(),user).unwrap().into_iter().find(|k|k.id!=child&&k.id!=parent).unwrap().id;
    f.req("PATCH",&format!("/api/account/keys/{other}"),Some(&cookie),None,true,None,json!({"enabled":false})).await;
    assert_eq!(f.req("PATCH",&path,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::OK);
}

#[tokio::test]
async fn passthrough_owner_directory_and_user_grants_are_explicit_and_scoped() {
    let f=Fixture::new();
    let route=db::passthrough::create(&f.state.conn(),&f.state.secrets,&serde_json::from_value(json!({"name":"Face","prefix":"/face/","upstream":"http://127.0.0.1:8066","enabled":true,"headers":[{"name":"api-key","value":"synthetic-hidden-header"}]})).unwrap()).unwrap();
    let(s,v,_)=f.admin("POST","/api/managed-users",json!({"username":"services","display_name":"Services","password":PASSWORD,"policy":{"allowed_services":[route.id]}})).await;
    assert_eq!(s,StatusCode::OK,"{v}");let uid=v["user"]["id"].as_i64().unwrap();
    let(_,cookie)=f.login("services",PASSWORD).await;
    for path in ["/api/account/services","/api/account/keys"] {
        let(s,v,h)=f.req("GET",path,Some(&cookie),None,false,None,json!({})).await;
        assert_eq!(s,StatusCode::OK,"{v}");assert_eq!(h["cache-control"],"no-store");
        assert_eq!(v["services"].as_array().unwrap().len(),1);assert_eq!(v["services"][0]["id"],route.id);
        assert_eq!(v["services"][0].as_object().unwrap().len(),7);
        assert!(!v.to_string().contains("synthetic-hidden-header"));assert!(v["services"][0].get("upstream").is_none());
    }
    let(s,key,_)=f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"inherited","policy":{"allowed_services":null}})).await;
    assert_eq!(s,StatusCode::OK,"{key}");
    let kid=key["key"]["id"].as_i64().unwrap();
    let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{kid}"),Some(&cookie),None,true,None,json!({"policy":{"allowed_services":null}})).await;
    assert_eq!(s,StatusCode::OK,"{v}");
    let auth=f.state.authenticate_context(key["secret"].as_str().unwrap().to_owned()).await.unwrap();
    let runtime=db::passthrough::match_route(&f.state.conn(),&f.state.secrets,"/face/check").unwrap().unwrap();
    assert!(db::passthrough::authorize(&f.state.conn(),&runtime,&auth).unwrap());
    let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{kid}"),Some(&cookie),None,true,None,json!({"policy":{"allowed_services":[route.id]}})).await;
    assert_eq!(s,StatusCode::OK,"null key can narrow to selected owner services: {v}");
    let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{kid}"),Some(&cookie),None,true,None,json!({"policy":{"allowed_services":[]}})).await;
    assert_eq!(s,StatusCode::OK,"{v}");
    let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{kid}"),Some(&cookie),None,true,None,json!({"policy":{"allowed_services":null}})).await;
    assert_eq!(s,StatusCode::FORBIDDEN,"inherited scope cannot erase an existing key restriction: {v}");
    let(s,v,_)=f.admin("PATCH",&format!("/api/managed-users/{uid}"),json!({"policy":{"allowed_services":[]}})).await;assert_eq!(s,StatusCode::OK,"{v}");
    assert!(!db::passthrough::authorize(&f.state.conn(),&runtime,&auth).unwrap());
    let(s,v,_)=f.admin("PATCH",&format!("/api/managed-users/{uid}"),json!({"policy":{"allowed_services":[999999]}})).await;assert_eq!(s,StatusCode::BAD_REQUEST,"{v}");
    let(s,v,_)=f.admin("PATCH",&format!("/api/managed-users/{uid}"),json!({"policy":{"allowed_services":null}})).await;assert_eq!(s,StatusCode::OK,"{v}");
    let(s,v,_)=f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"escalate","policy":{"allowed_services":[route.id]}})).await;
    assert_eq!(s,StatusCode::FORBIDDEN,"{v}");
    let(s,v,_)=f.req("GET","/api/account/services",None,None,false,None,json!({})).await;assert_eq!(s,StatusCode::UNAUTHORIZED,"{v}");
}

#[tokio::test]
async fn service_key_default_inherits_and_legacy_restrictions_remain_editable() {
    let f=Fixture::new();
    let a=db::passthrough::create(&f.state.conn(),&f.state.secrets,&serde_json::from_value(json!({"name":"A","prefix":"/service-a/","upstream":"http://127.0.0.1:8066","enabled":true})).unwrap()).unwrap();
    let b=db::passthrough::create(&f.state.conn(),&f.state.secrets,&serde_json::from_value(json!({"name":"B","prefix":"/service-b/","upstream":"http://127.0.0.1:8066","enabled":true})).unwrap()).unwrap();
    let(s,v,_)=f.admin("POST","/api/managed-users",json!({"username":"servicekeys","display_name":"Services","password":PASSWORD,"policy":{"allowed_services":[a.id]}})).await;
    assert_eq!(s,StatusCode::OK,"{v}");let uid=v["user"]["id"].as_i64().unwrap();let(_,cookie)=f.login("servicekeys",PASSWORD).await;
    let(s,v,_)=f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"default"})).await;
    assert_eq!(s,StatusCode::OK,"{v}");assert!(v["key"]["policy"]["allowed_services"].is_null());
    let key_id=v["key"]["id"].as_i64().unwrap();let secret=v["secret"].as_str().unwrap().to_owned();
    // An explicit cap must survive even when the current owner scope is narrower.
    let(s,v,_)=f.admin("PATCH",&format!("/api/vkeys/{key_id}"),json!({"policy":{"allowed_services":[a.id,b.id]}})).await;assert_eq!(s,StatusCode::OK,"{v}");
    let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{key_id}"),Some(&cookie),None,true,None,json!({"policy":{"allowed_services":null}})).await;
    assert_eq!(s,StatusCode::FORBIDDEN,"must preserve explicit cap for future owner grants: {v}");
    let(s,v,_)=f.admin("PATCH",&format!("/api/managed-users/{uid}"),json!({"policy":{"allowed_services":null}})).await;assert_eq!(s,StatusCode::OK,"{v}");
    for services in [json!([a.id,b.id]),json!([a.id])] {
        let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{key_id}"),Some(&cookie),None,true,None,json!({"name":"renamed","policy":{"allowed_services":services}})).await;
        assert_eq!(s,StatusCode::OK,"legacy key cap must remain editable: {v}");
    }
    let(s,v,_)=f.req("PATCH",&format!("/api/account/keys/{key_id}"),Some(&cookie),None,true,None,json!({"policy":{"allowed_services":[b.id]}})).await;assert_eq!(s,StatusCode::FORBIDDEN,"{v}");
    let(s,v,_)=f.req("POST","/v1/keys",None,Some(&secret),false,None,json!({"name":"outside","policy":{"allowed_services":[b.id]}})).await;assert_eq!(s,StatusCode::FORBIDDEN,"{v}");
    let(s,v,_)=f.req("POST","/v1/keys",None,Some(&secret),false,None,json!({"name":"subset","policy":{"allowed_services":[a.id]}})).await;assert_eq!(s,StatusCode::OK,"{v}");
    for path in [format!("/api/users/{uid}"),format!("/api/vkeys/{key_id}")] {
        let(s,v,_)=f.admin("PATCH",&path,json!({"policy":{"allowed_services":[999999]}})).await;assert_eq!(s,StatusCode::BAD_REQUEST,"{path}: {v}");
    }
    let(s,v,_)=f.admin("POST","/api/users",json!({"name":"bad-service","policy":{"allowed_services":[999999]}})).await;assert_eq!(s,StatusCode::BAD_REQUEST,"{v}");
}

async fn deletion_user(f: &Fixture, username: &str) -> (i64, String) {
    let (status, value, _) = f.admin("POST", "/api/managed-users", json!({
        "username":username,"display_name":username,"password":PASSWORD
    })).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let (_, cookie) = f.login(username, PASSWORD).await;
    (value["user"]["id"].as_i64().unwrap(), cookie)
}

#[tokio::test]
async fn deleted_revoked_key_hides_from_lists_but_preserves_ancestry_and_financial_history() {
    let f = Fixture::new();
    let (user, cookie) = deletion_user(&f, "key-delete-owner").await;
    let (parent, parent_secret, child, child_secret) = {
        let c = f.state.conn();
        let (parent, secret) = db::identity::create_key(&c, user, "retained parent", &Default::default(), None, None).unwrap();
        let (child, child_secret) = db::identity::create_key(&c, user, "retained child", &Default::default(), None, Some(parent.id)).unwrap();
        c.execute("INSERT INTO requests(ts_ms,endpoint,model,status,user_id,key_id) VALUES(1,'/v1/chat/completions','kept-model','success',?1,?2)",rusqlite::params![user,parent.id]).unwrap();
        let request = c.last_insert_rowid();
        c.execute("INSERT INTO billing_ledger(attempt_id,user_id,key_id,request_id,channel_id,model,input_bound,output_bound,reserved_micro,debit_micro,status,created_ms,settled_ms) VALUES('key-delete-kept',?1,?2,?3,99,'kept-model',0,0,0,7,'success',1,2)",rusqlite::params![user,parent.id,request]).unwrap();
        (parent.id, secret, child.id, child_secret)
    };
    assert!(f.state.authenticate_context(parent_secret.clone()).await.is_some());
    assert!(f.state.authenticate_context(child_secret.clone()).await.is_some());
    let path = format!("/api/account/keys/{parent}");
    assert_eq!(f.req("DELETE", &path, Some(&cookie), None, true, None, json!(null)).await.0, StatusCode::OK);
    let before = {
        let c = f.state.conn();
        let row = db::identity::key(&c, parent).unwrap().unwrap();
        (row.revoked_at, row.name, serde_json::to_value(row.policy).unwrap())
    };
    for _ in 0..2 {
        let (status, value, _) = f.req("POST", &format!("{path}/delete"), Some(&cookie), None, true, None, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{value}");
        assert_eq!(value["deleted"], true);
        assert_eq!(value["id"], parent);
        assert_eq!(value["key"]["id"], parent);
        assert!(value["key"].get("secret").is_none());
    }
    for (path, personal) in [("/api/account/keys".to_string(), true), (format!("/api/users/{user}/keys"), false)] {
        let (status, value, _) = if personal {
            f.req("GET", &path, Some(&cookie), None, false, None, json!(null)).await
        } else { f.admin("GET", &path, json!(null)).await };
        assert_eq!(status, StatusCode::OK, "{value}");
        let keys = value["keys"].as_array().unwrap();
        assert!(!keys.iter().any(|key| key["id"] == parent));
        assert!(keys.iter().any(|key| key["id"] == child), "hiding a parent must not erase its child metadata");
    }
    assert!(f.state.authenticate_context(parent_secret).await.is_none());
    assert!(f.state.authenticate_context(child_secret.clone()).await.is_none());
    assert_eq!(f.req("PATCH", &path, Some(&cookie), None, true, None, json!({"enabled":true})).await.0, StatusCode::NOT_FOUND, "deleted keys are no longer public editing targets");
    let (status, _, _) = f.admin("PATCH", &format!("/api/vkeys/{parent}"), json!({"enabled":true})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    // A child retaining its own enabled bit cannot bypass a revoked ancestor.
    f.admin("PATCH", &format!("/api/vkeys/{child}"), json!({"enabled":true})).await;
    assert!(f.state.authenticate_context(child_secret).await.is_none());
    let c = f.state.conn();
    assert!(db::settings::get(&c, &format!("deleted_key:{parent}")).unwrap().is_some());
    let row = db::identity::key(&c, parent).unwrap().unwrap();
    assert_eq!((row.revoked_at, row.name, serde_json::to_value(row.policy).unwrap()), before);
    assert!(!row.enabled);
    assert_eq!(db::identity::key(&c, child).unwrap().unwrap().parent_key_id, Some(parent));
    assert_eq!(c.query_row("SELECT count(*) FROM requests WHERE user_id=?1 AND key_id=?2 AND model='kept-model'",rusqlite::params![user,parent],|r|r.get::<_,i64>(0)).unwrap(),1);
    assert_eq!(c.query_row("SELECT debit_micro FROM billing_ledger WHERE attempt_id='key-delete-kept' AND key_id=?1",[parent],|r|r.get::<_,i64>(0)).unwrap(),7);
    assert!(c.query_row("SELECT count(*) FROM audit_events WHERE target_id=?1 AND action LIKE '%delete%'",[parent],|r|r.get::<_,i64>(0)).unwrap() >= 1);
}

#[tokio::test]
async fn key_delete_requires_inactive_state_ownership_browser_csrf_or_explicit_administrator() {
    let f = Fixture::new();
    let (user, cookie) = deletion_user(&f, "key-delete-scope").await;
    let (_, other_cookie) = deletion_user(&f, "key-delete-other").await;
    let (id, secret) = {
        let c = f.state.conn();
        let (key, secret) = db::identity::create_key(&c, user, "scoped deletion", &Default::default(), None, None).unwrap();
        (key.id, secret)
    };
    let own = format!("/api/account/keys/{id}");
    let delete = format!("{own}/delete");
    let admin = format!("/api/vkeys/{id}/delete");
    for path in [&delete, &admin] {
        let (status, _, _) = if path == &delete {
            f.req("POST", path, Some(&cookie), None, true, None, json!({})).await
        } else { f.admin("POST", path, json!({})).await };
        assert_eq!(status, StatusCode::CONFLICT, "active key cannot be deleted: {path}");
    }
    assert_eq!(f.req("PATCH", &own, Some(&cookie), None, true, None, json!({"enabled":false})).await.0, StatusCode::OK);
    assert_eq!(f.req("DELETE", &own, Some(&cookie), None, true, None, json!({})).await.0, StatusCode::OK);
    assert_eq!(f.req("POST", &delete, Some(&other_cookie), None, true, None, json!({})).await.0, StatusCode::NOT_FOUND);
    assert_eq!(f.req("POST", &delete, None, None, true, None, json!({})).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(f.req("POST", &delete, Some(&cookie), None, false, None, json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(f.req("POST", &delete, None, Some(&secret), true, None, json!({})).await.0, StatusCode::UNAUTHORIZED);
    assert_eq!(f.req("POST", &admin, Some(&cookie), None, true, None, json!({})).await.0, StatusCode::FORBIDDEN);
    assert_eq!(f.req("POST", &admin, None, Some(&secret), true, None, json!({})).await.0, StatusCode::UNAUTHORIZED);
    assert!(db::settings::get(&f.state.conn(), &format!("deleted_key:{id}")).unwrap().is_none(), "rejected calls must not hide the key");
    let (status, value, _) = f.admin("POST", &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    assert_eq!(value["deleted"], true);assert_eq!(value["id"], id);assert_eq!(value["key"]["id"], id);
    // A subsequent owner deletion is idempotent across the two management surfaces.
    assert_eq!(f.req("POST", &delete, Some(&cookie), None, true, None, json!({})).await.0, StatusCode::OK);
    for path in [format!("/api/users/{user}/keys"), "/api/vkeys/999999/delete".into()] {
        if path.ends_with("/keys") {
            assert!(!f.admin("GET", &path, json!(null)).await.1["keys"].as_array().unwrap().iter().any(|key|key["id"]==id));
        } else {assert_eq!(f.admin("POST", &path, json!({})).await.0,StatusCode::NOT_FOUND);}
    }
}

#[tokio::test]
async fn deleting_revoked_key_rolls_back_when_audit_cannot_be_persisted() {
    let f = Fixture::new();
    let (user, cookie) = deletion_user(&f, "key-delete-audit").await;
    let id = {
        let c = f.state.conn();
        let (key, _) = db::identity::create_key(&c, user, "audit retained", &Default::default(), None, None).unwrap();
        db::identity::revoke(&c, key.id).unwrap();
        c.execute_batch("CREATE TRIGGER reject_key_delete_audit BEFORE INSERT ON audit_events WHEN NEW.action LIKE '%delete%' BEGIN SELECT RAISE(ABORT,'audit unavailable'); END;").unwrap();
        key.id
    };
    for personal in [true,false] {
        let path = if personal {format!("/api/account/keys/{id}/delete")} else {format!("/api/vkeys/{id}/delete")};
        let (status, _, _) = if personal {f.req("POST", &path, Some(&cookie), None, true, None, json!({})).await} else {f.admin("POST", &path, json!({})).await};
        assert!(!status.is_success(), "deletion must not succeed without its audit event");
        let c = f.state.conn();
        assert!(db::settings::get(&c, &format!("deleted_key:{id}")).unwrap().is_none());
        let key = db::identity::key(&c, id).unwrap().unwrap();
        assert!(key.revoked_at.is_some());assert!(!key.enabled);
    }
    let (status, value, _) = f.req("GET", "/api/account/keys", Some(&cookie), None, false, None, json!(null)).await;
    assert_eq!(status,StatusCode::OK,"{value}");
    assert!(value["keys"].as_array().unwrap().iter().any(|key|key["id"]==id));
}

async fn reveal_test_key(f: &Fixture, user: i64, cookie: &str, admin: bool) -> (i64, String) {
    let (status, value, _) = if admin {
        f.admin("POST", &format!("/api/users/{user}/keys"), json!({"name":"reveal admin-created"})).await
    } else {
        f.req("POST", "/api/account/keys", Some(cookie), None, true, None, json!({"name":"reveal owner-created"})).await
    };
    assert_eq!(status, StatusCode::OK, "key creation must succeed");
    (value["key"]["id"].as_i64().unwrap(), value["secret"].as_str().unwrap().to_owned())
}

#[tokio::test]
async fn created_keys_reveal_exact_secret_from_encrypted_storage_without_exposing_list_or_audit() {
    let f = Fixture::new();
    let (user, cookie) = deletion_user(&f, "key-reveal-storage").await;
    for admin_created in [false, true] {
        let (id, secret) = reveal_test_key(&f, user, &cookie, admin_created).await;
        let (nonce, cipher): (Vec<u8>, Vec<u8>) = f.state.conn().query_row(
            "SELECT nonce,cipher FROM gateway_keys WHERE id=?1", [id], |r|Ok((r.get(0)?,r.get(1)?))
        ).unwrap();
        assert!(!nonce.is_empty());assert!(!cipher.is_empty());
        assert!(!cipher.windows(secret.len()).any(|bytes|bytes==secret.as_bytes()), "database must not contain plaintext key material");
        assert!(f.state.secrets.open(&nonce,&cipher).unwrap()==secret);
        let (wrong_master, _) = tokengo_server::crypto::SecretBox::generate();
        assert!(wrong_master.open(&nonce,&cipher).is_err(), "a different master key cannot decrypt stored credentials");
        for personal in [true,false] {
            let path = if personal {format!("/api/account/keys/{id}/reveal")} else {format!("/api/vkeys/{id}/reveal")};
            let (status, value, headers) = if personal {
                f.req("POST", &path, Some(&cookie), None, true, None, json!({})).await
            } else {f.admin("POST", &path, json!({})).await};
            assert_eq!(status, StatusCode::OK, "reveal must succeed for an authorized caller");
            assert!(value["key"].as_str()==Some(secret.as_str()), "reveal must return the original complete key");
            assert_eq!(headers["cache-control"],"no-store");
        }
        for personal in [true,false] {
            let (status, value, _) = if personal {
                f.req("GET", "/api/account/keys", Some(&cookie), None, false, None, json!(null)).await
            } else {f.admin("GET", &format!("/api/users/{user}/keys"), json!(null)).await};
            assert_eq!(status,StatusCode::OK);
            let row=value["keys"].as_array().unwrap().iter().find(|key|key["id"]==id).unwrap();
            assert_eq!(row["can_reveal"],true);
            for field in ["secret","nonce","cipher"] {assert!(row.get(field).is_none(), "metadata must not expose {field}");}
            assert!(!value.to_string().contains(&secret));
        }
        let c=f.state.conn();
        let mut statement=c.prepare("SELECT action,metadata_json FROM audit_events WHERE target_id=?1 AND action LIKE '%reveal%'").unwrap();
        let events=statement.query_map([id],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?))).unwrap().collect::<Result<Vec<_>,_>>().unwrap();
        assert!(events.len()>=2,"both administrator and owner reveal must be audited");
        for (action,metadata) in events {assert!(!action.contains(&secret));assert!(!metadata.contains(&secret));}
    }
}

#[tokio::test]
async fn key_reveal_requires_owner_browser_csrf_or_administrator_and_does_not_restore_revoked_keys() {
    let f=Fixture::new();
    let (user,cookie)=deletion_user(&f,"key-reveal-scope").await;
    let (_,other_cookie)=deletion_user(&f,"key-reveal-stranger").await;
    let (_,root_cookie)=f.login("admin",PASSWORD).await;
    let (id,secret)=reveal_test_key(&f,user,&cookie,false).await;
    assert!(f.state.authenticate_context(secret.clone()).await.is_some(),"bearer rejection must be tested using an otherwise valid credential");
    let own=format!("/api/account/keys/{id}");let reveal=format!("{own}/reveal");let admin=format!("/api/vkeys/{id}/reveal");
    for (path,cookie,bearer,csrf,origin,expected) in [
        (&reveal,None,None,true,None,StatusCode::UNAUTHORIZED),
        (&reveal,Some(cookie.as_str()),None,false,None,StatusCode::FORBIDDEN),
        (&reveal,Some(cookie.as_str()),None,true,Some("https://foreign.invalid"),StatusCode::FORBIDDEN),
        (&reveal,Some(other_cookie.as_str()),None,true,None,StatusCode::NOT_FOUND),
        (&reveal,None,Some(secret.as_str()),true,None,StatusCode::UNAUTHORIZED),
        (&reveal,Some(root_cookie.as_str()),None,true,None,StatusCode::FORBIDDEN),
        (&admin,None,None,true,None,StatusCode::UNAUTHORIZED),
        (&admin,Some(cookie.as_str()),None,true,None,StatusCode::FORBIDDEN),
        (&admin,None,Some(secret.as_str()),true,None,StatusCode::FORBIDDEN),
        (&admin,Some(root_cookie.as_str()),None,false,None,StatusCode::FORBIDDEN),
    ] {
        let (status,value,headers)=f.req("POST",path,cookie,bearer,csrf,origin,json!({})).await;
        assert_eq!(status,expected,"unexpected reveal authorization result for {path}");
        assert_eq!(headers["cache-control"],"no-store");
        assert!(!value.to_string().contains(&secret),"denied reveal must not expose key material");
    }
    let (status,value,headers)=f.req("POST",&admin,Some(&root_cookie),None,true,None,json!({})).await;
    assert_eq!(status,StatusCode::OK);assert!(value["key"].as_str()==Some(secret.as_str()));assert_eq!(headers["cache-control"],"no-store");
    assert_eq!(f.req("DELETE",&own,Some(&cookie),None,true,None,json!({})).await.0,StatusCode::OK);
    for personal in [true,false] {
        let (status,value,_)=if personal {f.req("POST",&reveal,Some(&cookie),None,true,None,json!({})).await}else{f.admin("POST",&admin,json!({})).await};
        assert_eq!(status,StatusCode::OK,"revocation does not erase encrypted viewing material");assert!(value["key"].as_str()==Some(secret.as_str()));
    }
    assert!(f.state.authenticate_context(secret.clone()).await.is_none(),"viewing a revoked key never re-enables it");
    assert_eq!(f.req("POST",&format!("{own}/delete"),Some(&cookie),None,true,None,json!({})).await.0,StatusCode::OK);
    for personal in [true,false] {
        let (status,value,_)=if personal {f.req("POST",&reveal,Some(&cookie),None,true,None,json!({})).await}else{f.admin("POST",&admin,json!({})).await};
        assert_eq!(status,StatusCode::NOT_FOUND);assert!(!value.to_string().contains(&secret));
    }
    assert!(f.state.authenticate_context(secret).await.is_none());
}

#[tokio::test]
async fn hash_only_legacy_keys_are_explicitly_unavailable_and_decryption_failure_never_returns_plaintext() {
    let f=Fixture::new();let(user,cookie)=deletion_user(&f,"key-reveal-legacy").await;
    let legacy={let c=f.state.conn();db::identity::create_key(&c,user,"hash only legacy",&Default::default(),None,None).unwrap().0.id};
    for personal in [true,false] {
        let path=if personal{format!("/api/account/keys/{legacy}/reveal")}else{format!("/api/vkeys/{legacy}/reveal")};
        let(status,value,_)=if personal{f.req("POST",&path,Some(&cookie),None,true,None,json!({})).await}else{f.admin("POST",&path,json!({})).await};
        assert_eq!(status,StatusCode::CONFLICT);assert_eq!(value["error"]["type"],"key_secret_unavailable");assert!(value["key"].is_null());
    }
    let (_,listed,_)=f.req("GET","/api/account/keys",Some(&cookie),None,false,None,json!(null)).await;
    assert_eq!(listed["keys"].as_array().unwrap().iter().find(|key|key["id"]==legacy).unwrap()["can_reveal"],false);
    let(id,secret)=reveal_test_key(&f,user,&cookie,false).await;
    let (wrong_master,_)=tokengo_server::crypto::SecretBox::generate();let(nonce,cipher)=wrong_master.seal(&secret).unwrap();
    f.state.conn().execute("UPDATE gateway_keys SET nonce=?2,cipher=?3 WHERE id=?1",rusqlite::params![id,nonce,cipher]).unwrap();
    for personal in [true,false] {
        let path=if personal{format!("/api/account/keys/{id}/reveal")}else{format!("/api/vkeys/{id}/reveal")};
        let(status,value,_)=if personal{f.req("POST",&path,Some(&cookie),None,true,None,json!({})).await}else{f.admin("POST",&path,json!({})).await};
        assert!(!status.is_success(),"unreadable encrypted material must fail closed");assert!(value["key"].is_null());assert!(!value.to_string().contains(&secret));
    }
}

#[tokio::test]
async fn reveal_audit_failure_hides_plaintext_and_encrypted_creation_failure_rolls_back_all_changes() {
    let f=Fixture::new();let(user,cookie)=deletion_user(&f,"key-reveal-atomic").await;
    let(id,secret)=reveal_test_key(&f,user,&cookie,false).await;
    f.state.conn().execute_batch("CREATE TRIGGER reject_key_reveal_audit BEFORE INSERT ON audit_events WHEN NEW.action LIKE '%reveal%' BEGIN SELECT RAISE(ABORT,'audit unavailable'); END;").unwrap();
    for personal in [true,false] {
        let path=if personal{format!("/api/account/keys/{id}/reveal")}else{format!("/api/vkeys/{id}/reveal")};
        let(status,value,_)=if personal{f.req("POST",&path,Some(&cookie),None,true,None,json!({})).await}else{f.admin("POST",&path,json!({})).await};
        assert!(!status.is_success());assert!(value["key"].is_null());assert!(!value.to_string().contains(&secret));
    }
    let snapshot=|| {
        let c=f.state.conn();
        (c.query_row("SELECT count(*) FROM gateway_keys WHERE user_id=?1",[user],|r|r.get::<_,i64>(0)).unwrap(),
         c.query_row("SELECT count(*) FROM billing_budgets",[],|r|r.get::<_,i64>(0)).unwrap(),
         c.query_row("SELECT count(*) FROM audit_events",[],|r|r.get::<_,i64>(0)).unwrap())
    };
    let before=snapshot();
    f.state.conn().execute_batch("CREATE TRIGGER reject_encrypted_key_insert BEFORE INSERT ON gateway_keys WHEN NEW.nonce IS NOT NULL OR NEW.cipher IS NOT NULL BEGIN SELECT RAISE(ABORT,'encrypted write unavailable'); END; CREATE TRIGGER reject_encrypted_key_update BEFORE UPDATE OF nonce,cipher ON gateway_keys WHEN NEW.nonce IS NOT NULL OR NEW.cipher IS NOT NULL BEGIN SELECT RAISE(ABORT,'encrypted write unavailable'); END;").unwrap();
    for personal in [true,false] {
        let(status,value,_)=if personal {
            f.req("POST","/api/account/keys",Some(&cookie),None,true,None,json!({"name":"must roll back owner","limit_micro":0})).await
        }else{f.admin("POST",&format!("/api/users/{user}/keys"),json!({"name":"must roll back admin"})).await};
        assert!(!status.is_success(),"creation cannot silently fall back to unrevealable hash-only storage");
        assert!(value["secret"].is_null());assert_eq!(snapshot(),before,"key, budget and audit writes must roll back atomically");
    }
}


#[tokio::test]
async fn disabled_keys_can_be_deleted_by_owner_or_admin_and_permanently_block_children() {
    let f=Fixture::new();
    let (user,cookie)=deletion_user(&f,"disabled-delete-owner").await;
    let (_,other_cookie)=deletion_user(&f,"disabled-delete-other").await;
    for personal in [true,false] {
        for self_pause in [false,true] {
            let (parent,secret,child,child_secret)={
                let c=f.state.conn();
                let (parent,secret)=db::identity::create_key(&c,user,"disabled parent",&Default::default(),None,None).unwrap();
                let (child,child_secret)=db::identity::create_key(&c,user,"retained child",&Default::default(),None,Some(parent.id)).unwrap();
                (parent.id,secret,child.id,child_secret)
            };
            let own=format!("/api/account/keys/{parent}");
            let admin=format!("/api/vkeys/{parent}");
            let (status,value,_)=if self_pause {f.req("PATCH",&own,Some(&cookie),None,true,None,json!({"enabled":false})).await} else {f.admin("PATCH",&admin,json!({"enabled":false})).await};
            assert_eq!(status,StatusCode::OK,"{value}");
            assert!(value["key"]["revoked_at"].is_null());
            if !self_pause {
                assert_eq!(f.req("PATCH",&own,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::FORBIDDEN,"admin-disabled key must not be resumed by its owner");
            }
            assert_eq!(f.req("POST",&format!("{own}/delete"),Some(&other_cookie),None,true,None,json!({})).await.0,StatusCode::NOT_FOUND);
            let path=if personal {format!("{own}/delete")} else {format!("{admin}/delete")};
            for _ in 0..2 {
                let (status,value,_)=if personal {f.req("POST",&path,Some(&cookie),None,true,None,json!({})).await} else {f.admin("POST",&path,json!({})).await};
                assert_eq!(status,StatusCode::OK,"{value}");assert_eq!(value["deleted"],true);
                assert!(value["key"]["revoked_at"].is_i64());assert_eq!(value["key"]["enabled"],false);
            }
            assert!(f.state.authenticate_context(secret).await.is_none());
            assert!(f.state.authenticate_context(child_secret).await.is_none());
            assert_eq!(f.admin("PATCH",&admin,json!({"enabled":true})).await.0,StatusCode::NOT_FOUND);
            assert_eq!(f.req("PATCH",&own,Some(&cookie),None,true,None,json!({"enabled":true})).await.0,StatusCode::NOT_FOUND);
            assert!(!f.admin("GET",&format!("/api/users/{user}/keys"),json!(null)).await.1["keys"].as_array().unwrap().iter().any(|k|k["id"]==parent));
            assert!(!f.req("GET","/api/account/keys",Some(&cookie),None,false,None,json!(null)).await.1["keys"].as_array().unwrap().iter().any(|k|k["id"]==parent));
            let c=f.state.conn();
            let retained=db::identity::key(&c,parent).unwrap().unwrap();assert!(retained.revoked_at.is_some());assert!(!retained.enabled);
            assert_eq!(db::identity::key(&c,child).unwrap().unwrap().parent_key_id,Some(parent));
            assert!(!db::identity::self_paused(&c,&retained).unwrap());
            assert_eq!(c.query_row("SELECT count(*) FROM audit_events WHERE target_id=?1 AND action='key.delete'",[parent],|r|r.get::<_,i64>(0)).unwrap(),1,"idempotent deletion must not duplicate audit events");
        }
    }
}

#[tokio::test]
async fn deleting_disabled_key_rolls_back_revocation_and_tombstone_when_audit_fails() {
    let f=Fixture::new();let (user,cookie)=deletion_user(&f,"disabled-delete-audit").await;
    let id={let c=f.state.conn();let (mut key,_)=db::identity::create_key(&c,user,"disabled audit retained",&Default::default(),None,None).unwrap();key.enabled=false;db::identity::update_key(&c,&key).unwrap();
        c.execute_batch("CREATE TRIGGER reject_disabled_delete_audit BEFORE INSERT ON audit_events WHEN NEW.action='key.delete' BEGIN SELECT RAISE(ABORT,'audit unavailable'); END;").unwrap();key.id};
    for personal in [true,false] {
        let path=if personal {format!("/api/account/keys/{id}/delete")}else{format!("/api/vkeys/{id}/delete")};
        let (status,_,_)=if personal {f.req("POST",&path,Some(&cookie),None,true,None,json!({})).await}else{f.admin("POST",&path,json!({})).await};
        assert!(!status.is_success());let c=f.state.conn();
        let retained=db::identity::key(&c,id).unwrap().unwrap();assert!(retained.revoked_at.is_none(),"failed audit must roll back implicit revocation");assert!(!retained.enabled);assert!(!db::identity::key_deleted(&c,id).unwrap());
    }
}

#[tokio::test]
async fn owner_can_edit_models_on_any_key_including_admin_created_or_edited_keys() {
    let f = Fixture::new();
    let (status, user, _) = f.admin("POST", "/api/managed-users", json!({
        "username":"model-owner","display_name":"Model owner","password":PASSWORD,
        "policy":{"allowed_models":["a","b","c"],"rpm":10}
    })).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    let user_id = user["user"]["id"].as_i64().unwrap();
    let (_, cookie) = f.login("model-owner", PASSWORD).await;
    let (status, created, _) = f.req("POST", "/api/account/keys", Some(&cookie), None, true, None,
        json!({"name":"my key","policy":{"allowed_models":["a"],"rpm":5}})).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let id = created["key"]["id"].as_i64().unwrap();
    let own = format!("/api/account/keys/{id}");
    let admin = format!("/api/vkeys/{id}");

    let (status, response, _) = f.admin("PATCH", &admin, json!({"name":"renamed"})).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let (status, response, _) = f.admin("PATCH", &admin,
        json!({"policy":{"allowed_models":["A"],"rpm":4}})).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    for models in [json!(["a","b"]), json!([]), json!(["b","c"])] {
        let (status, response, _) = f.req("PATCH", &own, Some(&cookie), None, true, None,
            json!({"policy":{"allowed_models":models,"rpm":4}})).await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(response["key"]["policy"]["allowed_models"], models);
    }
    for policy in [
        json!({"allowed_models":["outside"],"rpm":4}),
        json!({"allowed_models":null,"rpm":4}),
        json!({"allowed_models":["b"],"rpm":11}),
    ] {
        let (status, response, _) = f.req("PATCH", &own, Some(&cookie), None, true, None,
            json!({"policy":policy})).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{response}");
    }

    let (status, response, _) = f.admin("PATCH", &admin,
        json!({"policy":{"allowed_models":["b"],"rpm":4}})).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let (status, response, _) = f.req("PATCH", &own, Some(&cookie), None, true, None,
        json!({"policy":{"allowed_models":["b","c"],"rpm":4}})).await;
    assert_eq!(status, StatusCode::OK, "{response}");

    let (status, created, _) = f.admin("POST", &format!("/api/users/{user_id}/keys"),
        json!({"name":"admin key","policy":{"allowed_models":["a"],"rpm":5}})).await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let admin_created = created["key"]["id"].as_i64().unwrap();
    let (status, response, _) = f.req("PATCH", &format!("/api/account/keys/{admin_created}"),
        Some(&cookie), None, true, None,
        json!({"policy":{"allowed_models":["a","b"],"rpm":5}})).await;
    assert_eq!(status, StatusCode::OK, "{response}");

    let (status, response, _) = f.req("GET", "/api/account/keys", Some(&cookie), None, false, None, json!(null)).await;
    assert_eq!(status, StatusCode::OK, "{response}");
    let keys = response["keys"].as_array().unwrap();
    let find = |id| keys.iter().find(|key| key["id"] == id).unwrap();
    assert_eq!(find(id)["policy"]["allowed_models"], json!(["b","c"]));
    assert_eq!(find(admin_created)["policy"]["allowed_models"], json!(["a","b"]));
}

#[tokio::test]
async fn account_owner_can_set_delegated_key_models_without_bypassing_ancestor_lifecycle() {
    let f = Fixture::new();
    let (status, user, _) = f.admin("POST", "/api/managed-users", json!({
        "username":"delegated-models","display_name":"Delegated model owner","password":PASSWORD,
        "policy":{"allowed_models":["a","b"],"rpm":10}
    })).await;
    assert_eq!(status, StatusCode::OK, "{user}");
    let user_id = user["user"]["id"].as_i64().unwrap();
    let (status, parent, _) = f.admin("POST", &format!("/api/users/{user_id}/keys"), json!({
        "name":"delegating key","policy":{"allowed_models":["a"],"rpm":5}
    })).await;
    assert_eq!(status, StatusCode::OK, "{parent}");
    let parent_id = parent["key"]["id"].as_i64().unwrap();
    let parent_secret = parent["secret"].as_str().unwrap();

    let delegate = |models| f.req("POST", "/v1/keys", None, Some(parent_secret), false, None,
        json!({"name":"child key","policy":{"allowed_models":models,"rpm":5}}));
    assert_eq!(delegate(json!(["b"])).await.0, StatusCode::FORBIDDEN);
    let (status, child, _) = delegate(json!(["a"])).await;
    assert_eq!(status, StatusCode::OK, "{child}");
    let child_id = child["key"]["id"].as_i64().unwrap();
    let child_secret = child["secret"].as_str().unwrap().to_owned();
    let (_, cookie) = f.login("delegated-models", PASSWORD).await;
    let path = format!("/api/account/keys/{child_id}");

    // A rate-only edit must preserve the administrator-configured inherited model list.
    assert_eq!(f.admin("PATCH",&format!("/api/vkeys/{child_id}"),
        json!({"policy":{"allowed_models":null,"rpm":5}})).await.0, StatusCode::OK);
    let (status, updated, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
        json!({"policy":{"allowed_models":null,"rpm":4}})).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(updated["key"]["policy"]["allowed_models"].is_null());
    let effective = f.state.authenticate_context(child_secret.clone()).await.unwrap().effective_policy();
    assert_eq!(effective.allowed_models, Some(vec!["a".to_owned()]));

    let (status, updated, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
        json!({"policy":{"allowed_models":["b"],"rpm":5}})).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let effective = f.state.authenticate_context(child_secret.clone()).await.unwrap().effective_policy();
    assert_eq!(effective.allowed_models, Some(vec!["b".to_owned()]));
    assert_eq!(effective.rpm, Some(5));
    let (status, updated, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
        json!({"policy":{"allowed_models":["b"],"rpm":null}})).await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert!(updated["key"]["policy"]["rpm"].is_null());
    let effective = f.state.authenticate_context(child_secret.clone()).await.unwrap().effective_policy();
    assert_eq!(effective.rpm, Some(5));
    let (status, denied, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
        json!({"policy":{"allowed_models":["b"],"rpm":6}})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");

    assert_eq!(f.admin("PATCH",&format!("/api/vkeys/{parent_id}"),
        json!({"enabled":false})).await.0, StatusCode::OK);
    assert!(f.state.authenticate_context(child_secret).await.is_none());
}

#[tokio::test]
async fn account_owner_can_remove_and_restore_key_rate_limits() {
    let f = Fixture::new();
    for (name, account_rpm) in [("rate-unbounded", None), ("rate-bounded", Some(900))] {
        let (status, user, _) = f.admin("POST", "/api/managed-users", json!({
            "username":name, "display_name":name, "password":PASSWORD,
            "policy":{"rpm":account_rpm,"tpm":12000,"max_concurrent":8}
        })).await;
        assert_eq!(status, StatusCode::OK, "{user}");
        let user_id = user["user"]["id"].as_i64().unwrap();
        let (status, created, _) = f.admin("POST", &format!("/api/users/{user_id}/keys"), json!({
            "name":"rate-limits","policy":{"rpm":600,"tpm":3000,"max_concurrent":2}
        })).await;
        assert_eq!(status, StatusCode::OK, "{created}");
        let id = created["key"]["id"].as_i64().unwrap();
        let secret = created["secret"].as_str().unwrap().to_owned();
        let (_, cookie) = f.login(name, PASSWORD).await;
        let path = format!("/api/account/keys/{id}");

        let (status, response, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
            json!({"policy":{"rpm":null,"tpm":null,"max_concurrent":null}})).await;
        assert_eq!(status, StatusCode::OK, "{name}: {response}");
        let (status, response, _) = f.req("GET","/api/account/keys",Some(&cookie),None,false,None,json!(null)).await;
        assert_eq!(status, StatusCode::OK, "{response}");
        let saved = &response["keys"][0]["policy"];
        for field in ["rpm", "tpm", "max_concurrent"] {
            assert!(saved[field].is_null(), "{field}: {saved}");
        }
        let effective = f.state.authenticate_context(secret.clone()).await.unwrap().effective_policy();
        assert_eq!((effective.rpm, effective.tpm, effective.max_concurrent), (account_rpm, Some(12000), Some(8)));

        let (status, response, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
            json!({"policy":{"rpm":600,"tpm":3000,"max_concurrent":2}})).await;
        assert_eq!(status, StatusCode::OK, "{response}");
        let (status, response, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
            json!({"policy":{"rpm":700,"tpm":4000,"max_concurrent":3}})).await;
        assert_eq!(status, StatusCode::OK, "{response}");
        assert_eq!(response["key"]["policy"]["rpm"], 700);
        let (status, response, _) = f.req("PATCH",&path,Some(&cookie),None,true,None,
            json!({"policy":{"rpm":700,"tpm":12001,"max_concurrent":3}})).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{response}");
    }
}

#[tokio::test]
async fn directory_keeps_login_and_budget_associations_for_each_owner() {
    let f = Fixture::new();
    let a = f.user("Directory A");
    let b = f.user("Directory B");
    {
        let c = f.state.conn();
        let hash = db::sessions::hash_password(PASSWORD).unwrap();
        db::accounts::create(&c, "directory-a", "A", a, &hash).unwrap();
        db::accounts::create(&c, "directory-b", "B", b, &hash).unwrap();
        c.execute("INSERT OR REPLACE INTO billing_budgets(scope,scope_id,spent_micro,currency)
            VALUES('user',?1,123,'CNY'),('user',?1,456,'USD'),('key',?1,789,'CNY')", [a]).unwrap();
    }
    let (status, data, _) = f.admin("GET", "/api/managed-users", json!(null)).await;
    assert_eq!(status, StatusCode::OK);
    let users = data["users"].as_array().unwrap();
    for (owner, login) in [(a, "directory-a"), (b, "directory-b")] {
        let row = users.iter().find(|u| u["id"] == owner).unwrap();
        assert_eq!(row["accounts"].as_array().unwrap().len(), 1);
        assert_eq!(row["accounts"][0]["username"], login);
        if owner == a { assert_eq!(row["budget"]["spent_micro"], 123); }
        else { assert!(row["budget"].is_null()); }
    }
    assert_eq!(data["root_accounts"][0]["role"], "root");
}
