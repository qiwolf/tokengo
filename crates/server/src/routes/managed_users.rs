//! One product user: a stable entitlement owner plus private login credentials.
//! Existing identity, key ancestry, pricing and financial ledger IDs stay intact.
use super::{
    ApiError,
    accounts::{self, Browser},
    operations::ManagementGrant,
};
use crate::{
    SharedState,
    db::{
        self, accounts as credentials, billing,
        identity::{self, Policy},
        model_routes,
    },
};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Path, State},
    routing::{get, patch, post},
};
use rusqlite::{Connection, params};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

const MAX_ACTIVE_KEYS: usize = 32;
fn invalid(e: impl std::fmt::Display) -> ApiError {
    ApiError::bad_request(e.to_string())
}
fn forbidden() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::FORBIDDEN,
        "policy_broadening",
        "只能在本人授权和现有密钥限制内缩小权限或有效期",
    )
}
fn dbbad(e: impl std::fmt::Display) -> db::DbError {
    db::DbError::Other(e.to_string())
}
fn nullable<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<i64>>, D::Error> {
    Option::<i64>::deserialize(d).map(Some)
}
pub fn router() -> Router<SharedState> {
    Router::new()
        .route("/api/managed-users", get(list).post(create))
        .route("/api/managed-users/{id}", patch(update).delete(delete))
        .route("/api/managed-users/{id}/login-credential", post(add_login))
        .route("/api/account/services", get(own_services))
        .route("/api/account/keys", get(own_keys).post(own_create))
        .route("/api/account/keys/{id}/delete", post(own_delete))
        .route("/api/account/keys/{id}/reveal",post(own_reveal).layer(axum::middleware::map_response(super::identity::reveal_no_store)))
        .route(
            "/api/account/keys/{id}",
            patch(own_update).delete(own_revoke),
        )
        .layer(DefaultBodyLimit::max(65536))
        .layer(axum::middleware::map_response(accounts::json_errors))
}
fn require_root(root: &ManagementGrant, c: &Connection) -> Result<(), ApiError> {
    if root.valid(c)? {
        Ok(())
    } else {
        Err(ApiError::unauthorized("登录已失效"))
    }
}
fn owner(browser: &Browser, c: &Connection) -> Result<identity::User, ApiError> {
    let id = browser.owner(c)?.ok_or_else(|| {
        ApiError::new(
            axum::http::StatusCode::FORBIDDEN,
            "user_required",
            "此操作只供普通用户使用",
        )
    })?;
    identity::user(c, id)?
        .filter(|u| u.enabled)
        .ok_or_else(|| ApiError::unauthorized("用户不可用"))
}
fn budget(c: &Connection, scope: &str, id: i64) -> db::Result<Option<billing::Budget>> {
    Ok(billing::budgets(c, Some(scope), Some(id))?
        .into_iter()
        .next())
}
fn user_view(c: &Connection, u: &identity::User) -> db::Result<Value> {
    let accounts: Vec<_> = credentials::accounts(c)?.into_iter()
        .filter(|a| a.user_id == Some(u.id)).collect();
    user_with_details(u, &accounts, budget(c, "user", u.id)?.as_ref())
}
fn user_with_details(
    u: &identity::User, accounts: &[credentials::Account], budget: Option<&billing::Budget>,
) -> db::Result<Value> {
    let mut value = serde_json::to_value(u).map_err(dbbad)?;
    value["accounts"] = json!(accounts);
    value["budget"] = json!(budget);
    value["budget_enforcement"] = json!(false);
    Ok(value)
}
fn key_view(c: &Connection, k: &identity::VKey) -> db::Result<Value> {
    let mut value = serde_json::to_value(k).map_err(dbbad)?;
    value["budget"] = json!(budget(c, "key", k.id)?);
    value["budget_enforcement"] = json!(false);
    value["can_reveal"]=json!(db::gateway_keys::can_reveal(c,k.id)?);
    let paused=identity::self_paused(c,k)?;
    let user_valid=identity::user(c,k.user_id)?.is_some_and(|u|u.enabled);
    let parent_valid=if let Some(parent)=k.parent_key_id { identity::context(c,parent)?.is_some_and(|a|a.user_id==k.user_id) } else { true };
    let capacity=k.enabled || identity::keys(c,k.user_id)?.iter().filter(|key|key.enabled && key.revoked_at.is_none() && key.expires_at.is_none_or(|t|t>db::now_ms())).count()<MAX_ACTIVE_KEYS;
    value["self_paused"]=json!(paused);
    value["can_enable"]=json!(user_valid && parent_valid && capacity && k.revoked_at.is_none() && k.expires_at.is_none_or(|t|t>db::now_ms()) && (k.enabled || paused));
    Ok(value)
}
fn audit(c: &Connection, actor: i64, event: &str, kind: &str, id: i64) -> db::Result<()> {
    c.execute("INSERT INTO audit_events(ts_ms,action,target_type,target_id,metadata_json) VALUES(?1,?2,?3,?4,?5)", params![db::now_ms(),event,kind,id,json!({"actor_account_id":actor}).to_string()])?;
    Ok(())
}
fn full(c: &Connection) -> db::Result<()> {
    c.pragma_update(None, "synchronous", "FULL")?;
    Ok(())
}
async fn list(root: ManagementGrant, State(state): State<SharedState>) -> Result<Json<Value>, ApiError> {
    let c = state.conn();
    require_root(&root, &c)?;
    let users = identity::users(&c)?;
    let accounts = credentials::accounts(&c)?;
    let budgets = billing::user_budgets(&c)?;
    drop(c);

    let mut by_owner = std::collections::HashMap::<i64, Vec<_>>::new();
    let mut roots = Vec::new();
    for account in accounts {
        if account.role == "root" {
            roots.push(account.clone());
        }
        if let Some(owner) = account.user_id {
            by_owner.entry(owner).or_default().push(account);
        }
    }
    let users = users.iter().map(|u| {
        let accounts = by_owner.get(&u.id).map(Vec::as_slice).unwrap_or_default();
        user_with_details(u, accounts, budgets.get(&u.id))
    }).collect::<db::Result<Vec<_>>>()?;
    Ok(Json(json!({"users":users,"root_accounts":roots})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewUser {
    username: String,
    password: String,
    display_name: String,
    #[serde(default)]
    policy: Policy,
    // Compatibility only: local money limits no longer enforce admission.
    #[serde(default, rename = "limit_micro")]
    _limit_micro: Option<Value>,
}
async fn create(
    root: ManagementGrant,
    State(state): State<SharedState>,
    Json(body): Json<NewUser>,
) -> Result<Json<Value>, ApiError> {
    let name = credentials::username(&body.username).map_err(invalid)?;
    credentials::password(&body.password).map_err(invalid)?;
    credentials::display_name(&body.display_name).map_err(invalid)?;
    body.policy.validate().map_err(invalid)?;
    if matches!(name.as_str(), "admin" | "root")
        || body.policy.admin_access
    {
        return Err(invalid("普通用户资料无效"));
    }
    let hash = accounts::hash(&state, body.password).await?;
    let c = state.conn();
    require_root(&root, &c)?;
    full(&c)?;
    let value = credentials::atomic(&c, || {
        db::passthrough::validate_service_grants(&c,None,body.policy.allowed_services.as_deref())?;
        let u = identity::create_user(&c, &body.display_name, "user", &body.policy)?;
        credentials::create(&c, &name, &body.display_name, u.id, &hash)?;
        audit(
            &c,
            root.actor_account_id(),
            "managed_user.create",
            "user",
            u.id,
        )?;
        user_view(&c, &u)
    })
    .map_err(invalid)?;
    Ok(Json(json!({"user":value})))
}
async fn delete(root: ManagementGrant, State(state): State<SharedState>, Path(id): Path<i64>) -> Result<Json<Value>,ApiError> {
    let c=state.conn();
    require_root(&root,&c)?;
    identity::user(&c,id)?.ok_or_else(||ApiError::not_found("用户不存在"))?;
    if id==1 { return Err(ApiError::new(axum::http::StatusCode::FORBIDDEN,"protected_user","管理员身份不能删除，请在账号安全中管理")); }
    full(&c)?;
    credentials::atomic(&c,||db::lifecycle::archive_user(&c,id,root.actor_account_id()))
        .map_err(|e|ApiError::new(axum::http::StatusCode::CONFLICT,"user_delete_blocked",e.to_string()))?;
    Ok(Json(json!({"deleted":true,"archived":true,"history_preserved":true})))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UserPatch {
    display_name: Option<String>,
    enabled: Option<bool>,
    policy: Option<Policy>,
    password: Option<String>,
    // Accept legacy clients without applying or persisting their money limit.
    #[serde(default, rename = "limit_micro")]
    _limit_micro: Option<Value>,
}
async fn update(
    root: ManagementGrant,
    State(state): State<SharedState>,
    Path(id): Path<i64>,
    Json(body): Json<UserPatch>,
) -> Result<Json<Value>, ApiError> {
    if let Some(v) = &body.display_name {
        credentials::display_name(v).map_err(invalid)?;
    }
    if let Some(v) = &body.policy {
        v.validate().map_err(invalid)?;
    }
    let hash = if let Some(p) = body.password {
        credentials::password(&p).map_err(invalid)?;
        Some(accounts::hash(&state, p).await?)
    } else {
        None
    };
    let c = state.conn();
    require_root(&root, &c)?;
    full(&c)?;
    let mut u = identity::user(&c, id)?.ok_or_else(|| ApiError::not_found("用户不存在"))?;
    let linked = credentials::accounts(&c)?
        .into_iter()
        .filter(|a| a.user_id == Some(id))
        .collect::<Vec<_>>();
    if hash.is_some() && linked.is_empty() {
        return Err(invalid("此用户尚未启用登录，请先设置登录账号"));
    }
    if hash.is_some() && linked.len() > 1 {
        return Err(invalid(
            "此用户有多个旧版登录凭证，请分别管理密码，不能批量重置",
        ));
    }
    if let Some(v) = &body.display_name {
        u.name = v.trim().to_owned();
    }
    if let Some(v) = body.enabled {
        u.enabled = v;
    }
    if let Some(v) = body.policy {
        db::passthrough::validate_service_grants(&c,u.policy.allowed_services.as_deref(),v.allowed_services.as_deref()).map_err(invalid)?;
        u.policy = v;
    }
    let value=credentials::atomic(&c,||{
        identity::update_user(&c,&u)?;
        for a in &linked{
            if let Some(v)=&body.display_name{c.execute("UPDATE panel_accounts SET display_name=?1 WHERE id=?2",params![v.trim(),a.id])?;}
            if let Some(v)=body.enabled{c.execute("UPDATE panel_accounts SET enabled=?1 WHERE id=?2",params![v,a.id])?;}
            if let Some(v)=&hash{c.execute("UPDATE panel_accounts SET password_hash=?1 WHERE id=?2",params![v,a.id])?;}
        }
        c.execute("INSERT INTO audit_events(ts_ms,action,target_type,target_id,metadata_json) VALUES(?1,'managed_user.update','user',?2,?3)",params![db::now_ms(),id,json!({"actor_account_id":root.actor_account_id()}).to_string()])?;
        user_view(&c,&u)
    }).map_err(invalid)?;
    Ok(Json(json!({"user":value})))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LoginCredential {
    username: String,
    password: String,
    display_name: Option<String>,
}
async fn add_login(
    root: ManagementGrant,
    State(state): State<SharedState>,
    Path(id): Path<i64>,
    Json(body): Json<LoginCredential>,
) -> Result<Json<Value>, ApiError> {
    let name = credentials::username(&body.username).map_err(invalid)?;
    credentials::password(&body.password).map_err(invalid)?;
    if matches!(name.as_str(), "admin" | "root") {
        return Err(invalid("此登录名保留给管理员"));
    }
    if let Some(v) = &body.display_name {
        credentials::display_name(v).map_err(invalid)?;
    }
    let hash = accounts::hash(&state, body.password).await?;
    let c = state.conn();
    require_root(&root, &c)?;
    let u = identity::user(&c, id)?.ok_or_else(|| ApiError::not_found("用户不存在"))?;
    if credentials::accounts(&c)?
        .iter()
        .any(|a| a.user_id == Some(id))
    {
        return Err(invalid("该用户已有登录凭证，不能重复关联"));
    }
    let value = credentials::atomic(&c, || {
        let a = credentials::create(
            &c,
            &name,
            body.display_name.as_deref().unwrap_or(&u.name),
            id,
            &hash,
        )?;
        audit(
            &c,
            root.actor_account_id(),
            "managed_user.login_enabled",
            "panel_account",
            a.id,
        )?;
        user_view(&c, &u)
    })
    .map_err(invalid)?;
    Ok(Json(json!({"user":value})))
}
fn safe_policy(u: &identity::User) -> Policy {
    let mut p = u.policy.clone();
    p.admin_access = false;
    p
}
fn without_models_and_rate_limits(policy: &Policy) -> Policy {
    Policy {
        allowed_models: None,
        rpm: None,
        tpm: None,
        max_concurrent: None,
        ..policy.clone()
    }
}

fn rate_limit_changes_within(proposed: &Policy, current: &Policy, ceiling: &Policy) -> bool {
    fn allowed<T: Ord>(proposed: Option<T>, current: Option<T>, ceiling: Option<T>) -> bool {
        // An omitted KEY limit inherits the enclosing rate cap at admission.
        proposed == current || proposed.is_none_or(|value| ceiling.is_none_or(|cap| value <= cap))
    }
    allowed(proposed.rpm, current.rpm, ceiling.rpm)
        && allowed(proposed.tpm, current.tpm, ceiling.tpm)
        && allowed(proposed.max_concurrent, current.max_concurrent, ceiling.max_concurrent)
}

fn rate_limit_above_scope() -> ApiError {
    ApiError::new(
        axum::http::StatusCode::FORBIDDEN,
        "policy_broadening",
        "限流设置不能超过账号或父密钥的上限",
    )
}

async fn own_services(browser: Browser, State(state): State<SharedState>) -> Result<Json<Value>, ApiError> {
    let c=state.conn();let u=owner(&browser,&c)?;
    Ok(Json(json!({"services":db::passthrough::services_for_user(&c,u.id)?,"policy":safe_policy(&u)})))
}
async fn own_keys(
    browser: Browser,
    State(state): State<SharedState>,
) -> Result<Json<Value>, ApiError> {
    let c = state.conn();
    let u = owner(&browser, &c)?;
    let policy = safe_policy(&u);
    let auth = identity::AuthContext {
        user_id: u.id,
        key_id: 0,
        role: "user".into(),
        user_policy: policy.clone(),
        key_policy: Policy::default(),
        ancestor_key_ids: vec![],
        expires_at: None,
        policy_version: String::new(),
    };
    let mut models = Vec::new();
    let mut model_metadata = Vec::new();
    let channel_rows = db::channels::list(&c)?;
    for m in model_routes::build_routes(&c,&channel_rows)?.into_iter().filter(|route|route.routed()) {
        if model_routes::visible(&c, &m.name)?
            && crate::gateway::permitted_model(&c, &auth, &m.name)?
        {
            model_metadata.push(json!({"id":m.name,"model_parameters":crate::model_parameters::for_route(&c,&auth,&m,&channel_rows)?}));
            models.push(m.name);
        }
    }
    if auth.permits_model(model_routes::AUTO_NAME) && model_routes::auto_available(&c)? {
        let mut eligible = false;
        for kind in [
            tokengo_shared::ModelKind::Chat,
            tokengo_shared::ModelKind::Embeddings,
            tokengo_shared::ModelKind::Rerank,
        ] {
            if model_routes::auto_candidates(&c, kind, false, db::now_ms())?
                .iter()
                .any(|name| {
                    models
                        .iter()
                        .any(|m| tokengo_shared::same_model_name(m, name))
                })
            {
                eligible = true;
            }
        }
        if eligible {
            models.insert(0, model_routes::AUTO_NAME.to_owned());
        }
    }
    // The child VKey picker receives the same shared entry grants as /v1/models.
    models.extend(crate::db::shared_virtual_routes::alias_names(&c, &auth, db::now_ms()).map_err(|e| ApiError::new(axum::http::StatusCode::FORBIDDEN, e.code, e.message))?);
    models.sort(); models.dedup();
    for name in &models {
        if !model_metadata.iter().any(|row|row["id"]==name.as_str()) {model_metadata.push(json!({"id":name,"model_parameters":crate::model_parameters::unknown(true)}));}
    }
    model_metadata.sort_by(|a,b|a["id"].as_str().cmp(&b["id"].as_str()));
    let keys = identity::keys(&c, u.id)?
        .iter()
        .map(|k| key_view(&c, k))
        .collect::<db::Result<Vec<_>>>()?;
    Ok(Json(
        json!({"keys":keys,"services":db::passthrough::services_for_user(&c,u.id)?,"policy":policy,"budget":budget(&c,"user",u.id)?,"budget_enforcement":false,"models":models,"model_metadata":model_metadata,"max_active_keys":MAX_ACTIVE_KEYS}),
    ))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewKey {
    name: String,
    policy: Option<Policy>,
    expires_at: Option<i64>,
    // Accept legacy clients without applying or persisting their money limit.
    #[serde(default, rename = "limit_micro")]
    _limit_micro: Option<Value>,
}
async fn own_create(
    browser: Browser,
    State(state): State<SharedState>,
    Json(body): Json<NewKey>,
) -> Result<Json<Value>, ApiError> {
    identity::validate_name(&body.name).map_err(invalid)?;
    let c = state.conn();
    let u = owner(&browser, &c)?;
    full(&c)?;
    let p = body.policy.unwrap_or_else(|| {let mut p=safe_policy(&u);p.allowed_services=None;p});
    p.validate().map_err(invalid)?;
    let legacy_service_escalation=u.policy.allowed_services.is_none() && p.allowed_services.as_ref().is_some_and(|ids|!ids.is_empty());
    if legacy_service_escalation || p.admin_access || !p.no_broader_than(&safe_policy(&u)) {
        return Err(forbidden());
    }
    let value = credentials::atomic(&c, || {
        let now = db::now_ms();
        let active = identity::keys(&c, u.id)?
            .iter()
            .filter(|k| k.enabled && k.revoked_at.is_none() && k.expires_at.is_none_or(|t| t > now))
            .count();
        if active >= MAX_ACTIVE_KEYS {
            return Err(dbbad("活动密钥已达32把，请先停用或撤销旧密钥"));
        }
        let (key, secret) = identity::create_key_recoverable(&c, &state.secrets, u.id, &body.name, &p, body.expires_at, None)?;
        audit(
            &c,
            browser.credential.account.id,
            "account.key_create",
            "gateway_key",
            key.id,
        )?;
        Ok(json!({"key":key_view(&c,&key)?,"secret":secret}))
    })
    .map_err(invalid)?;
    Ok(Json(value))
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct KeyPatch {
    name: Option<String>,
    policy: Option<Policy>,
    enabled: Option<bool>,
    #[serde(default, deserialize_with = "nullable")]
    expires_at: Option<Option<i64>>,
    // Accept legacy clients without applying or persisting their money limit.
    #[serde(default, rename = "limit_micro")]
    _limit_micro: Option<Value>,
    #[serde(default)]
    revoke: bool,
}
async fn own_update(
    browser: Browser,
    State(state): State<SharedState>,
    Path(id): Path<i64>,
    Json(body): Json<KeyPatch>,
) -> Result<Json<Value>, ApiError> {
    let c = state.conn();
    let u = owner(&browser, &c)?;
    full(&c)?;
    let mut row = identity::key(&c, id)?
        .filter(|k| k.user_id == u.id)
        .ok_or_else(|| ApiError::not_found("密钥不存在"))?;
    if identity::key_deleted(&c,id)? { return Err(ApiError::not_found("密钥不存在")); }
    let was_enabled=row.enabled;
    let was_self_paused=identity::self_paused(&c,&row)?;
    if row.revoked_at.is_some() {
        return Err(forbidden());
    }
    if body.enabled==Some(true) {
        if (!row.enabled && !was_self_paused) || row.expires_at.is_some_and(|t|t<=db::now_ms()) { return Err(forbidden()); }
        if let Some(parent)=row.parent_key_id {
            if identity::context(&c,parent)?.is_none_or(|a|a.user_id!=u.id) { return Err(forbidden()); }
        }
        let active=identity::keys(&c,u.id)?.iter().filter(|k|k.enabled && k.revoked_at.is_none() && k.expires_at.is_none_or(|t|t>db::now_ms())).count();
        if !row.enabled && active>=MAX_ACTIVE_KEYS { return Err(invalid("活动密钥已达32把，请先停用或撤销其他密钥")); }
        row.enabled=true;
    }
    let mut owner_selected_models = false;
    if let Some(p) = body.policy {
        p.validate().map_err(invalid)?;
        let account_limits = safe_policy(&u);
        let models_changed = !(p.models_within(&row.policy) && row.policy.models_within(&p));
        let prior_restrictions = without_models_and_rate_limits(&row.policy);
        let proposed_restrictions = without_models_and_rate_limits(&p);
        let restrictions_changed = proposed_restrictions != prior_restrictions;
        // Service inheritance must preserve an explicit restriction on this key.
        let service_widening = p.allowed_services.is_none() && row.policy.allowed_services.is_some();
        let legacy_service_escalation=u.policy.allowed_services.is_none() && p.allowed_services.as_ref().is_some_and(|ids| {
            ids.iter().any(|id|row.policy.allowed_services.as_ref().is_none_or(|old|!old.contains(id)))
        });
        if legacy_service_escalation
            || service_widening
            || p.admin_access
            || (models_changed && !p.models_within(&account_limits))
            || (restrictions_changed
                && (!proposed_restrictions.no_broader_than(&prior_restrictions)
                    || !proposed_restrictions.no_broader_than(&without_models_and_rate_limits(&account_limits))))
        {
            return Err(forbidden());
        }
        if !rate_limit_changes_within(&p, &row.policy, &account_limits) {
            return Err(rate_limit_above_scope());
        }
        if let Some(parent) = row.parent_key_id {
            let auth = identity::context(&c, parent)?.ok_or_else(forbidden)?;
            let parent_limits = auth.effective_policy();
            owner_selected_models = models_changed;
            if auth.user_id != u.id
                || (restrictions_changed
                    && !proposed_restrictions.no_broader_than(&without_models_and_rate_limits(&parent_limits)))
            {
                return Err(forbidden());
            }
            if !rate_limit_changes_within(&p, &row.policy, &parent_limits) {
                return Err(rate_limit_above_scope());
            }
        }
        row.policy = p;
    }
    if let Some(v) = body.name {
        identity::validate_name(&v).map_err(invalid)?;
        row.name = v;
    }
    if let Some(expiry) = body.expires_at.filter(|expiry| *expiry != row.expires_at) {
        if expiry.is_some_and(|v| v <= db::now_ms())
            || row
                .expires_at
                .is_some_and(|cap| expiry.is_none_or(|v| v > cap))
        {
            return Err(forbidden());
        }
        if let Some(parent) = row.parent_key_id {
            let a = identity::context(&c, parent)?.ok_or_else(forbidden)?;
            if a.expires_at
                .is_some_and(|cap| expiry.is_none_or(|v| v > cap))
            {
                return Err(forbidden());
            }
        }
        row.expires_at = expiry;
    }
    if body.enabled == Some(false) {
        row.enabled = false;
    }
    if body.revoke {
        row.enabled = false;
        row.revoked_at = Some(db::now_ms());
    }
    let value = credentials::atomic(&c, || {
        identity::update_key(&c, &row)?;
        if owner_selected_models {
            db::settings::set_bool(&c, &identity::owner_model_selection_setting(id), true)?;
        }
        if body.enabled==Some(false) && was_enabled && !body.revoke {
            db::settings::set(&c,&format!("self_paused_key:{id}"),&u.id.to_string())?;
        }
        if body.revoke { identity::clear_self_pause(&c,id)?; }
        audit(
            &c,
            browser.credential.account.id,
            "account.key_update",
            "gateway_key",
            id,
        )?;
        key_view(&c, &row)
    })
    .map_err(invalid)?;
    Ok(Json(json!({"key":value})))
}
async fn own_revoke(
    browser: Browser,
    State(state): State<SharedState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let c = state.conn();
    let u = owner(&browser, &c)?;
    let row = identity::key(&c, id)?
        .filter(|k| k.user_id == u.id)
        .ok_or_else(|| ApiError::not_found("密钥不存在"))?;
    let value = credentials::atomic(&c, || {
        identity::revoke(&c, id)?;
        audit(
            &c,
            browser.credential.account.id,
            "account.key_revoke",
            "gateway_key",
            id,
        )?;
        key_view(&c, &identity::key(&c, row.id)?.unwrap())
    })
    .map_err(invalid)?;
    Ok(Json(json!({"key":value})))
}

/// Browser ownership is checked against the physical row so repeated deletes are
/// idempotent while another user's key remains indistinguishable from missing.
async fn own_delete(
    browser: Browser,
    State(state): State<SharedState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, ApiError> {
    let c=state.conn();
    let u=owner(&browser,&c)?;
    let row=identity::key(&c,id)?
        .filter(|k|k.user_id==u.id)
        .ok_or_else(||ApiError::not_found("密钥不存在"))?;
    if row.enabled && row.revoked_at.is_none() { return Err(ApiError::new(axum::http::StatusCode::CONFLICT,"key_not_revoked","请先停用或撤销密钥，再从列表删除")); }
    let value=credentials::atomic(&c,|| {
        let changed=identity::delete_key(&c,id)?;
        if changed {
            c.execute("INSERT INTO audit_events(ts_ms,action,target_type,target_id,metadata_json) VALUES(?1,'key.delete','key',?2,?3)",params![db::now_ms(),id,json!({"actor_account_id":browser.credential.account.id,"user_id":u.id,"physical_record_retained":true}).to_string()])?;
        }
        key_view(&c,&identity::key(&c,id)?.ok_or_else(||db::DbError::Other("Key not found".into()))?)
    }).map_err(invalid)?;
    Ok(Json(json!({"key":value,"deleted":true,"id":id})))
}

async fn own_reveal(browser:Browser,State(state):State<SharedState>,Path(id):Path<i64>)->Result<Json<Value>,ApiError> {
    let c=state.conn();let u=owner(&browser,&c)?;
    let row=identity::key(&c,id)?.filter(|k|k.user_id==u.id).ok_or_else(||ApiError::not_found("密钥不存在"))?;
    if identity::key_deleted(&c,id)? {return Err(ApiError::not_found("密钥不存在"));}
    let secret=db::gateway_keys::reveal(&c,&state.secrets,id)?.ok_or_else(||ApiError::new(axum::http::StatusCode::CONFLICT,"key_secret_unavailable","此历史 Key 仅保存哈希，无法恢复完整内容；请新建 Key 并更新客户端"))?;
    credentials::atomic(&c,|| {
        c.execute("INSERT INTO audit_events(ts_ms,action,target_type,target_id,metadata_json) VALUES(?1,'key.reveal','key',?2,?3)",params![db::now_ms(),id,json!({"actor_account_id":browser.credential.account.id,"user_id":row.user_id}).to_string()])?;
        Ok(())
    })?;
    Ok(Json(json!({"key":secret})))
}
