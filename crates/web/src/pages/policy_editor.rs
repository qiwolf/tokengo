//! Typed, lossless policy controls shared by administrators and key owners.
use leptos::prelude::*;
use serde_json::{Value, json};
use tokengo_shared::same_model_name;

pub fn default_policy() -> Value {
    serde_json::from_str(crate::admin_api::POLICY).unwrap()
}
pub fn validate(p: &Value) -> Result<(), String> {
    let Some(o) = p.as_object() else {
        return Err("策略数据无效，请重新读取。".into());
    };
    if o.keys().any(|k| {
        !matches!(
            k.as_str(),
            "allowed_models"
                | "allowed_services"
                | "allowed_channels"
                | "allow_paid"
                | "admin_access"
                | "rpm"
                | "tpm"
                | "max_concurrent"
        )
    }) {
        return Err("策略含当前页面不认识的字段，已阻止有损保存；请升级或刷新。".into());
    }
    for k in ["rpm", "tpm", "max_concurrent"] {
        if !p[k].is_null()
            && p[k].as_u64().is_none_or(|n| {
                n == 0
                    || n > if k == "tpm" {
                        i64::MAX as u64
                    } else {
                        u32::MAX as u64
                    }
            })
        {
            return Err("限流必须留空或填写正整数。".into());
        }
    }
    for k in ["allow_paid", "admin_access"] {
        if p.get(k).is_some_and(|v| !v.is_boolean()) {
            return Err("权限开关数据无效。".into());
        }
    }
    if !p["allowed_models"].is_null()
        && p["allowed_models"]
            .as_array()
            .is_none_or(|a| a.len() > 256 || a.iter().any(|v| v.as_str().is_none_or(str::is_empty)))
    {
        return Err("模型授权数据无效。".into());
    }
    if !p["allowed_services"].is_null() && p["allowed_services"].as_array().is_none_or(|a| a.len()>256 || a.iter().any(|v|v.as_i64().is_none_or(|n|n<=0))) { return Err("透传服务授权数据无效。".into()); }
    if !p["allowed_channels"].is_null()
        && p["allowed_channels"]
            .as_array()
            .is_none_or(|a| a.len() > 256 || a.iter().any(|v| v.as_i64().is_none_or(|n| n <= 0)))
    {
        return Err("来源授权数据无效。".into());
    }
    Ok(())
}
fn mode(p: &Value, k: &str) -> &'static str {
    if p[k].is_null() { "all" } else { "selected" }
}
fn set_mode(p: RwSignal<Value>, k: &'static str, v: &str) {
    p.update(|p| p[k] = if v == "all" { Value::Null } else { json!([]) })
}
fn toggle(p: RwSignal<Value>, k: &str, value: Value, on: bool) {
    p.update(|p| {
        let mut a = p[k].as_array().cloned().unwrap_or_default();
        a.retain(|x| x != &value);
        if on {
            a.push(value)
        }
        p[k] = json!(a);
    })
}
/// Only the server's visible catalog can introduce grants. Historical names are
/// returned separately and never become unselected options for new grants.
pub fn visible_model_names(routes: &crate::model::ModelRoutesResp) -> Vec<String> {
    let mut names = routes.models.iter().filter(|m|m.visible&&!m.internal_only&&m.enabled&&m.routed).map(|m|m.name.clone()).collect::<Vec<_>>();
    names.extend(routes.shared_virtual_models.iter().filter(|m|m.enabled).map(|m|m.name.clone()));
    names.sort(); names.dedup(); names
}
fn authorization_options(policy: &Value, visible: &[String]) -> (Vec<String>, Vec<String>) {
    let mut choices = visible.iter().filter(|n|!n.is_empty()).cloned().collect::<Vec<_>>();
    choices.sort(); choices.dedup();
    let mut retained = policy["allowed_models"].as_array().into_iter().flatten()
        .filter_map(Value::as_str).filter(|name| !choices.iter().any(|choice| same_model_name(choice, name)))
        .map(str::to_owned).collect::<Vec<_>>();
    retained.sort(); retained.dedup();
    (choices, retained)
}
fn revoke_model(policy: &mut Value, name: &str) {
    if let Some(models) = policy["allowed_models"].as_array_mut() {
        models.retain(|model| !model.as_str().is_some_and(|old| same_model_name(old, name)));
    }
}
/// New users explicitly start without service grants; legacy null remains unchanged on edit.
pub fn new_user_policy() -> Value { let mut p=default_policy(); p["allowed_services"]=json!([]); p }
pub fn service_options(policy:&Value, catalog:&[Value])->(Vec<(i64,String)>,Vec<i64>) {
    let mut choices=catalog.iter().filter(|s|s["enabled"]==true).filter_map(|s|Some((s["id"].as_i64().filter(|id|*id>0)?,format!("{} · {}",s["name"].as_str().unwrap_or("透传服务"),s["prefix"].as_str().unwrap_or(""))))).collect::<Vec<_>>();
    choices.sort_by(|a,b|a.1.cmp(&b.1));choices.dedup_by_key(|s|s.0);
    let mut retained=policy["allowed_services"].as_array().into_iter().flatten().filter_map(Value::as_i64).filter(|id|!choices.iter().any(|s|s.0==*id)).collect::<Vec<_>>();retained.sort();retained.dedup();(choices,retained)
}
/// Service source IDs are selectable without modifying any existing source grant.
fn source_options(channels:&[(i64,String)],services:&[Value],current:&[Value])->Vec<(i64,String)> {
    let mut options=channels.to_vec();
    for service in services {
        if let Some(id)=service["channel_id"].as_i64().filter(|id|*id>0) {
            if !options.iter().any(|(n,_)|*n==id) {
                options.push((id,format!("透传服务：{}",service["name"].as_str().unwrap_or("未命名服务"))));
            }
        }
    }
    for id in current.iter().filter_map(Value::as_i64) {
        if !options.iter().any(|(n,_)|*n==id) {options.push((id,format!("已有来源 #{id}")));}
    }
    options
}
fn revoke_service(policy:&mut Value,id:i64){if let Some(ids)=policy["allowed_services"].as_array_mut(){ids.retain(|v|v.as_i64()!=Some(id));}}
pub fn inherit_policy(mut p: Value, parent: &Value, original: Option<&Value>) -> Value {
    for field in ["allowed_models", "allowed_channels"] {
        if p[field].is_null() && original.is_none_or(|policy| !policy[field].is_null()) {
            p[field] = parent[field].clone();
        }
    }
    // Creation keeps the existing defaults. On edit, an empty rate limit
    // keeps following the current account and parent KEY limits.
    if original.is_none() {
        for field in ["rpm", "tpm", "max_concurrent"] {
            if p[field].is_null() {
                p[field] = parent[field].clone();
            }
        }
    }
    p["admin_access"] = json!(false);
    p
}
pub use crate::fmt::usd_input as money_input;
pub fn optional_limit(s:&str)->Result<Option<i64>,String>{let s=s.trim();if s.is_empty(){return Ok(None)}let parts=s.split('.').collect::<Vec<_>>();let bad=||"金额需为非负数，最多6位小数；不支持科学计数。".to_string();if parts.len()>2||parts[0].is_empty()||!parts[0].bytes().all(|c|c.is_ascii_digit()){return Err(bad())}let whole=parts[0].parse::<i64>().map_err(|_|bad())?;let fraction=parts.get(1).copied().unwrap_or("");if fraction.len()>6||!fraction.bytes().all(|c|c.is_ascii_digit()){return Err(bad())}let mut decimals=fraction.to_owned();while decimals.len()<6{decimals.push('0');}let decimal=decimals.parse::<i64>().map_err(|_|bad())?;whole.checked_mul(1_000_000).and_then(|n|n.checked_add(decimal)).map(Some).ok_or_else(bad)}
pub fn expiry_value(s: &str) -> Result<Option<i64>, String> {
    if s.is_empty() {
        return Ok(None);
    }
    let n = js_sys::Date::new(&wasm_bindgen::JsValue::from_str(s)).get_time();
    if !n.is_finite() {
        return Err("请选择有效到期日期。".into());
    }
    Ok(Some(n as i64))
}
pub fn expiry_input(ms: Option<i64>) -> String {
    ms.map(|n| {
        let d = js_sys::Date::new(&wasm_bindgen::JsValue::from_f64(n as f64));
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}",
            d.get_full_year(),
            d.get_month() + 1,
            d.get_date(),
            d.get_hours(),
            d.get_minutes()
        )
    })
    .unwrap_or_default()
}
pub fn budget_label(b:&Value)->String{if b.is_null(){return "暂无消费记录".into()}format!("累计 {} · 历史预留 {} {}",b["spent_micro"].as_i64().map(money_input).unwrap_or_else(||"未知".into()),b["reserved_micro"].as_i64().map(money_input).unwrap_or_else(||"未知".into()),crate::fmt::currency_of(b))}
/// Read-only historical accounting, independent of legacy spending limits and freeze flags.
#[component]
pub fn BudgetUsage(budget: Signal<Value>) -> impl IntoView {
    view! {
        <div class="workspace-budget-usage" aria-label="已保存的消费用量">
            <span class="workspace-budget-label">"消费用量"</span>
            <div class="workspace-budget-tags">
                <span class="workspace-budget-tag"><span>"已使用"</span><strong>{move||budget.get()["spent_micro"].as_i64().map(|n|format!("{} {}",money_input(n),crate::fmt::currency_of(&budget.get()))).unwrap_or_else(||"未知".into())}</strong></span>
                <span class="workspace-budget-tag"><span>"历史预留金额"</span><strong>{move||budget.get()["reserved_micro"].as_i64().map(|n|format!("{} {}",money_input(n),crate::fmt::currency_of(&budget.get()))).unwrap_or_else(||"未知".into())}</strong></span>
            </div>
        </div>
    }
}
#[component]
pub fn PolicyEditor(
    policy: RwSignal<Value>,
    #[prop(into)] models: Signal<Vec<String>>,
    channels: RwSignal<Vec<(i64, String)>>,
    services: RwSignal<Vec<Value>>,
    prefix: &'static str,
    #[prop(default = false)] admin: bool,
    #[prop(default = false)] key_scope: bool,
    #[prop(optional)] restricted_services: Option<Signal<bool>>,
    #[prop(default = true)] show_access: bool,
    #[prop(default = true)] show_limits: bool,
    #[prop(default = true)] show_validation: bool,
) -> impl IntoView {
    let search = RwSignal::new(String::new());
    let services_locked = move || restricted_services.is_some_and(|locked|locked.get());
    view! {<div class="policy-editor">
    <Show when=move||show_validation&&validate(&policy.get()).is_err()><p class="banner bad" role="alert">{move||validate(&policy.get()).err().unwrap_or_default()}</p></Show>
    <Show when=move||show_access><div class="account-field"><label for=format!("{prefix}-models")>"模型授权"</label><select id=format!("{prefix}-models") prop:value=move||mode(&policy.get(),"allowed_models") on:change=move|e|set_mode(policy,"allowed_models",&event_target_value(&e))><option value="all">{if key_scope{"继承用户的模型权限"}else{"所有当前及未来模型"}}</option><option value="selected">"仅勾选的模型（未选即禁止）"</option></select></div>
    <Show when=move||!policy.get()["allowed_models"].is_null()>
    <label class="account-field"><span>"搜索可见模型"</span><input type="search" prop:value=search on:input=move|e|search.set(event_target_value(&e))/></label>
    <div class="policy-options">{move||{
        let p=policy.get(); let current=p["allowed_models"].as_array();
        let (choices,_)=authorization_options(&p,&models.get()); let query=search.get().to_lowercase();
        choices.into_iter().filter(|n|n.to_lowercase().contains(&query)).map(|n|{
            let checked=current.into_iter().flatten().filter_map(Value::as_str).any(|old|same_model_name(old,&n));let label=n.clone();
            view!{<label class="account-check"><input type="checkbox" prop:checked=checked on:change=move|e|{
                let enabled=event_target_checked(&e);
                policy.update(|p| {
                    revoke_model(p,&n);
                    if let Some(models) = p["allowed_models"].as_array_mut().filter(|_| enabled) {
                        models.push(json!(n));
                    }
                });
            }/>{label}</label>}
        }).collect_view()
    }}</div>
    <Show when=move || key_scope && models.with(Vec::is_empty)><p class="account-help" role="status">"该用户暂无可选模型。"</p></Show>
    <p class="account-help">{if key_scope{"只可勾选用户已获授权且当前可选的模型。未勾选任何模型且没有保留授权时，禁止调用。"}else{"这里只列出可公开调用的模型及已启用的管理员共享模型；仅内部调用模型不能直接授权。未勾选任何模型且没有保留授权时，禁止调用。"}}</p>
    <Show when=move||!authorization_options(&policy.get(),&models.get()).1.is_empty()>
    <details class="policy-retained-grants"><summary>{move||format!("{} {} 项",if key_scope{"已有不可选授权"}else{"已有兼容授权"},authorization_options(&policy.get(),&models.get()).1.len())}</summary>
        <p class="account-help">{if key_scope{"这些模型不在用户当前的可选范围内。已有的 Key 配置可撤销，实际调用仍受用户授权和模型访问限制。"}else{"这些模型已隐藏、设为仅内部调用或不在当前目录中。保留旧授权不会解除仅内部调用限制；撤销后不再可选。"}}</p>
        <div class="policy-options">{move||authorization_options(&policy.get(),&models.get()).1.into_iter().map(|n|{let label=n.clone();view!{<div class="account-check"><span>{label}</span><button type="button" class="ghost danger" aria-label=format!("撤销 {n} 的已有授权") on:click=move |_|policy.update(|p|revoke_model(p,&n))>"撤销授权"</button></div>}}).collect_view()}</div>
    </details></Show></Show>
    <div class="account-field"><label for=format!("{prefix}-services")>"透传服务授权"</label><select disabled=services_locked id=format!("{prefix}-services") prop:value=move||mode(&policy.get(),"allowed_services") on:change=move|e|set_mode(policy,"allowed_services",&event_target_value(&e))><option value="all">{if admin{"保留逐 Key 授权 / 不额外限制"}else{"继承用户授权 / 不额外限制"}}</option><option value="selected">"仅勾选的服务（未选即禁止）"</option></select></div>
    <Show when=services_locked><p class="account-help">"此 Key 已限定透传服务，只能缩小范围。如需恢复继承，请联系管理员。"</p></Show>
    <p class="account-help">{if admin{"为用户勾选服务后，其 Key 可继承使用；Key 中的勾选只会缩小范围。保留旧的逐 Key 模式不会自动授予全部服务。"}else{"服务和模型分别授权；此处只能缩小管理员授予的服务范围。"}}</p>
    <Show when=move||!policy.get()["allowed_services"].is_null()><div class="policy-options">{move||{let p=policy.get();let current=p["allowed_services"].as_array().cloned().unwrap_or_default();service_options(&p,&services.get()).0.into_iter().map(|(id,label)|{let checked=current.contains(&json!(id));view!{<label class="account-check"><input type="checkbox" prop:checked=checked on:change=move|e|toggle(policy,"allowed_services",json!(id),event_target_checked(&e))/>{label}</label>}}).collect_view()}}</div>
    <Show when=move||service_options(&policy.get(),&services.get()).0.is_empty()><p class="account-help">"没有可新增授权的已启用服务。已有授权保留；管理员可到“透传服务”添加或启用。"</p></Show>
    <Show when=move||!service_options(&policy.get(),&services.get()).1.is_empty()><details><summary>"已有停用或不在目录中的服务授权"</summary><div class="policy-options">{move||service_options(&policy.get(),&services.get()).1.into_iter().map(|id|view!{<div class="account-check"><span>{format!("服务 #{id}（当前不可用）")}</span><button type="button" class="ghost danger" on:click=move |_|policy.update(|p|revoke_service(p,id))>"撤销授权"</button></div>}).collect_view()}</div></details></Show></Show>
    <label class="account-check"><input type="checkbox" prop:checked=move||policy.get()["allow_paid"].as_bool().unwrap_or(true) on:change=move|e|policy.update(|p|p["allow_paid"]=json!(event_target_checked(&e)))/>"允许使用付费来源（仍需用户和 Key 授权）"</label>
    </Show><Show when=move||show_limits><div class="policy-limits">{[("rpm","每分钟请求数"),("tpm","每分钟 Token 上限"),("max_concurrent","最大并发")].into_iter().map(|(key,label)|view!{<label class="account-field"><span>{label}</span><input type="number" min="1" step="1" placeholder="继承 / 不额外限制" prop:value=move||policy.get()[key].as_u64().map(|n|n.to_string()).unwrap_or_default() on:input=move|e|{let s=event_target_value(&e);policy.update(|p|p[key]=if s.is_empty(){Value::Null}else{s.parse::<u64>().map(|n|json!(n)).unwrap_or_else(|_|json!(s))})}/></label>}).collect_view()}</div>
    </Show><Show when=move||show_access><details><summary>"高级：来源范围"</summary><label class="account-field"><span>"可用来源"</span><select prop:value=move||mode(&policy.get(),"allowed_channels") on:change=move|e|set_mode(policy,"allowed_channels",&event_target_value(&e))><option value="all">"继承 / 不额外限制"</option><option value="selected">"仅勾选的来源（未选即禁止）"</option></select></label><Show when=move||!policy.get()["allowed_channels"].is_null()><div class="policy-options">{move||{let p=policy.get();let current=p["allowed_channels"].as_array().cloned().unwrap_or_default();source_options(&channels.get(),&services.get(),&current).into_iter().map(|(id,label)|{let checked=current.contains(&json!(id));view!{<label class="account-check"><input type="checkbox" prop:checked=checked on:change=move|e|toggle(policy,"allowed_channels",json!(id),event_target_checked(&e))/>{label}</label>}}).collect_view()}}</div></Show></details>
    <Show when=move||admin&&policy.get()["admin_access"]==true><p class="account-help">"此旧用户/密钥保留管理接口权限；本页面不会静默删除该权限。"</p></Show>
    </Show><Show when=move||show_limits><p class="account-help">"限流留空表示继承；用户、Key 和父密钥限制同时生效。TPM 是速率限制，不是套餐 Token 余额。"</p></Show>
    </div>}
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn model_options_and_revocation_follow_gateway_name_matching() {
        let mut policy = json!({"allowed_models": [" MODEL-A ", "old"]});
        let (choices, retained) = authorization_options(&policy, &["model-a".into()]);
        assert_eq!(choices, vec!["model-a"]);
        assert_eq!(retained, vec!["old"]);
        revoke_model(&mut policy, "model-a");
        assert_eq!(policy["allowed_models"], json!(["old"]));
    }
    #[test]
    fn editing_other_fields_preserves_null_empty_and_hidden_acl() {
        let mut p = default_policy();
        p["allowed_models"] = json!(["hidden-legacy-high"]);
        p["allowed_channels"] = json!([]);
        p["rpm"] = json!(4);
        assert!(validate(&p).is_ok());
        assert_eq!(p["allowed_models"], json!(["hidden-legacy-high"]));
        assert_eq!(mode(&p, "allowed_channels"), "selected");
        p["allowed_models"] = Value::Null;
        assert_eq!(mode(&p, "allowed_models"), "all");
    }
    #[test]
    fn unknown_fields_and_invalid_limits_cannot_be_saved() {
        let mut p = default_policy();
        p["future_permission"] = json!(true);
        assert!(validate(&p).is_err());
        let mut p = default_policy();
        p["rpm"] = json!(0);
        assert!(validate(&p).is_err());
        p["rpm"] = json!(u64::MAX);
        assert!(validate(&p).is_err());
    }
    #[test]
    fn self_service_inherits_limits_without_widening_or_erasing_empty_acl() {
        let parent = json!({"allowed_models":["hidden"],"allowed_channels":[],"rpm":3,"tpm":null,"max_concurrent":2});
        let child = inherit_policy(default_policy(), &parent, None);
        assert_eq!(child["allowed_models"], json!(["hidden"]));
        assert_eq!(child["allowed_channels"], json!([]));
        assert_eq!(child["rpm"], 3);
        assert_eq!(child["admin_access"], false);
        let original = default_policy();
        let edited = inherit_policy(original.clone(), &parent, Some(&original));
        assert!(edited["allowed_models"].is_null());
        assert!(edited["allowed_channels"].is_null());
        let explicit = json!({"allowed_models":["hidden"],"allowed_channels":[1]});
        let changed = inherit_policy(default_policy(), &parent, Some(&explicit));
        assert_eq!(changed["allowed_models"], parent["allowed_models"]);
        assert_eq!(changed["allowed_channels"], json!([]));
        for field in ["rpm", "tpm", "max_concurrent"] {
            assert!(edited[field].is_null(), "{field} must stay inherited after an edit");
        }
    }
    #[test]
    fn consumption_summary_does_not_reapply_legacy_limits_or_freezes() {
        let legacy=json!({"limit_micro":0,"frozen":true,"spent_micro":1200000,"reserved_micro":300000,"currency":"CNY"});
        assert_eq!(budget_label(&legacy),"累计 1.2 · 历史预留 0.3 CNY");
        let mut other=legacy.clone();other["limit_micro"]=json!(999999999);other["frozen"]=json!(false);
        assert_eq!(budget_label(&legacy),budget_label(&other));
        assert_eq!(budget_label(&Value::Null),"暂无消费记录");
    }
    #[test]
    fn money_zero_is_not_unlimited() {
        assert_eq!(optional_limit("0").unwrap(), Some(0));
        assert_eq!(optional_limit("0.000001").unwrap(),Some(1));
        assert_eq!(optional_limit("12.345678").unwrap(),Some(12_345_678));
        assert_eq!(optional_limit(&money_input(80_000)).unwrap(),Some(80_000));
        assert!(optional_limit("1.0000001").is_err());
        assert!(optional_limit("1e6").is_err());
        assert!(optional_limit("9223372036854775807").is_err());
        assert_eq!(optional_limit("").unwrap(), None);
        assert!(optional_limit("-1").is_err());
    }
    #[test]
    fn authorization_catalog_uses_real_visibility_not_model_suffixes() {
        let routes=crate::model::ModelRoutesResp {
            models:vec![
                crate::model::NameRoute{name:"visible-high".into(),visible:true,enabled:true,routed:true,..Default::default()},
                crate::model::NameRoute{name:"ordinary-hidden".into(),visible:false,..Default::default()},
                crate::model::NameRoute{name:"visible-high".into(),visible:true,enabled:true,routed:true,..Default::default()},
            ],..Default::default()
        };
        let visible=visible_model_names(&routes);
        assert_eq!(visible,vec!["visible-high"]);
        let mut p=default_policy();p["allowed_models"]=json!([]);
        let (choices,retained)=authorization_options(&p,&visible);
        assert_eq!(choices,vec!["visible-high"]);
        assert!(retained.is_empty(),"ungranted hidden names must never appear as choices");
    }
    #[test]
    fn authorization_catalog_includes_enabled_shared_names_but_excludes_internal_targets() {
        let routes=crate::model::ModelRoutesResp {
            models:vec![
                crate::model::NameRoute{name:"public".into(),visible:true,enabled:true,routed:true,..Default::default()},
                crate::model::NameRoute{name:"gpu-target".into(),visible:true,internal_only:true,..Default::default()},
                crate::model::NameRoute{name:"cloud-target".into(),visible:false,..Default::default()},
            ],
            shared_virtual_models:vec![
                crate::model::SharedVirtualModel{name:"shared-fallback".into(),enabled:true},
                crate::model::SharedVirtualModel{name:"paused-shared".into(),enabled:false},
                crate::model::SharedVirtualModel{name:"public".into(),enabled:true},
            ],..Default::default()
        };
        assert_eq!(visible_model_names(&routes),vec!["public","shared-fallback"]);
    }
    #[test]
    fn historical_hidden_and_unknown_grants_are_separate_and_lossless() {
        let mut p=default_policy();p["allowed_models"]=json!(["visible","hidden","unknown-legacy"]);
        let original=p["allowed_models"].clone();
        let (choices,retained)=authorization_options(&p,&["visible".into()]);
        assert_eq!(choices,vec!["visible"]);
        assert_eq!(retained,vec!["hidden","unknown-legacy"]);
        p["rpm"]=json!(8);assert!(validate(&p).is_ok());
        assert_eq!(p["allowed_models"],original,"editing limits cannot rewrite the model ACL");
        revoke_model(&mut p,"hidden");
        assert_eq!(p["allowed_models"],json!(["visible","unknown-legacy"]));
        let (choices,retained)=authorization_options(&p,&["visible".into()]);
        assert!(!choices.iter().any(|n|n=="hidden"));
        assert_eq!(retained,vec!["unknown-legacy"],"revoked historical grants cannot be re-added from the chooser");
    }
    #[test]
    fn revoking_last_legacy_grant_keeps_explicit_deny_and_catalog_failure_never_widens() {
        let mut p=default_policy();p["allowed_models"]=json!(["hidden"]);
        let (choices,retained)=authorization_options(&p,&[]);
        assert!(choices.is_empty());assert_eq!(retained,vec!["hidden"]);
        revoke_model(&mut p,"hidden");
        assert_eq!(p["allowed_models"],json!([]));assert_eq!(mode(&p,"allowed_models"),"selected");
        revoke_model(&mut p,"absent");assert_eq!(p["allowed_models"],json!([]));
        p["allowed_models"]=Value::Null;revoke_model(&mut p,"absent");
        assert!(p["allowed_models"].is_null(),"no-op revoke cannot invent a whitelist");
    }

    #[test]
    fn disabled_and_unrouted_models_are_not_new_authorization_choices() {
        let routes=crate::model::ModelRoutesResp{models:vec![
            crate::model::NameRoute{name:"ready".into(),visible:true,enabled:true,routed:true,..Default::default()},
            crate::model::NameRoute{name:"disabled-fixture".into(),visible:true,enabled:false,routed:true,..Default::default()},
            crate::model::NameRoute{name:"unrouted-fixture".into(),visible:true,enabled:true,routed:false,..Default::default()},
        ],..Default::default()};
        assert_eq!(visible_model_names(&routes),vec!["ready"]);
    }
    #[test]
    fn services_preserve_legacy_null_explicit_deny_and_key_inheritance() {
        let mut old=default_policy(); assert!(old["allowed_services"].is_null());
        old["rpm"]=json!(8);assert!(validate(&old).is_ok());assert!(old["allowed_services"].is_null());
        assert_eq!(new_user_policy()["allowed_services"],json!([]));
        let mut parent=default_policy(); parent["allowed_services"]=json!([3,5]);
        let inherited=inherit_policy(default_policy(),&parent,None);
        assert!(inherited["allowed_services"].is_null(),"Key inheritance must remain dynamic, not become an explicit service grant");
        let mut child=default_policy();child["allowed_services"]=json!([]);
        assert_eq!(inherit_policy(child,&parent,None)["allowed_services"],json!([]));
        for invalid in [json!([0]),json!([-1]),json!(["3"]),json!("all")] {old["allowed_services"]=invalid;assert!(validate(&old).is_err());}
    }
    #[test]
    fn service_options_never_offer_disabled_or_missing_entries_as_new_grants() {
        let mut p=default_policy();p["allowed_services"]=json!([3,4,99]);
        let catalog=vec![json!({"id":3,"name":"Faces","prefix":"/face/","enabled":true}),json!({"id":4,"name":"Paused","prefix":"/pause/","enabled":false})];
        let original=p.clone();let (choices,retained)=service_options(&p,&catalog);
        assert_eq!(choices,vec![(3,"Faces · /face/".into())]);assert_eq!(retained,vec![4,99]);assert_eq!(p,original);
        revoke_service(&mut p,4);assert_eq!(p["allowed_services"],json!([3,99]));
        assert_eq!(service_options(&p,&[]).1,vec![3,99]);
        revoke_service(&mut p,3);revoke_service(&mut p,99);assert_eq!(p["allowed_services"],json!([]));
        p["allowed_services"]=Value::Null;revoke_service(&mut p,3);assert!(p["allowed_services"].is_null());
    }

    #[test]
    fn service_sources_are_selectable_without_granting_or_materializing_inheritance() {
        let channels=vec![(1,"LLM source".into()),(3,"Existing shared source".into())];
        let services=vec![json!({"id":11,"channel_id":2,"name":"Faces","enabled":true}),json!({"id":12,"channel_id":3,"name":"Duplicate","enabled":true})];
        let mut p=default_policy();p["allowed_models"]=json!([]);p["allowed_services"]=json!([11]);p["allowed_channels"]=json!([1,99]);
        let original=p.clone();
        assert_eq!(source_options(&channels,&services,p["allowed_channels"].as_array().unwrap()),vec![(1,"LLM source".into()),(3,"Existing shared source".into()),(2,"透传服务：Faces".into()),(99,"已有来源 #99".into())]);
        assert_eq!(p,original,"listing sources cannot grant them or change model/service ACLs");
        p["allowed_channels"]=Value::Null;let original=p.clone();
        assert_eq!(source_options(&channels,&services,&[]).len(),3);assert_eq!(p,original);assert!(p["allowed_channels"].is_null());
        assert!(inherit_policy(p,&default_policy(),None)["allowed_services"].as_array().is_some_and(|ids|ids==&vec![json!(11)]));
    }

}
