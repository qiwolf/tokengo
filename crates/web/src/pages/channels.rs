//! 服务商渠道由 provider_channels 展示；本模块保留按父层限定的连接编辑器。
//! 连接 ID、地址、密钥、协议与模型映射保持独立，不从名称或域名推断服务商。
//! 模型取消勾选仅停用并保留配置；重新勾选恢复原映射。
//! 元数据获取走普通目录或绑定 OAuth 账号的安全目录，不自动发送推理请求。

use leptos::prelude::*;

use crate::Ctx;
use crate::api;
use crate::fmt;
use crate::model::{Channel, HeaderPair, ModelPair, UpstreamModel};
use crate::pages::PageHead;

/// Form controls retain the complete stored protocol object and its native preference order.
fn protocol_names(raw:&str)->Vec<String> {
    serde_json::from_str::<serde_json::Value>(raw).ok().and_then(|v|v["native"].as_array().cloned()).unwrap_or_default().iter().filter_map(|v|v.as_str().map(str::to_string)).collect()
}
fn protocol_flag(raw:&str,field:&str)->bool {
    serde_json::from_str::<serde_json::Value>(raw).ok().is_some_and(|v|v[field]==true)
}
enum ProtocolChange<'a>{Native(&'a str,bool),Primary(&'a str),Flag(&'a str,bool)}
fn edit_protocol(raw:&str,change:ProtocolChange<'_>)->String {
    let Ok(mut value)=serde_json::from_str::<serde_json::Value>(raw)else{return raw.into()};
    if !value.is_object(){return raw.into()}
    let mut native=protocol_names(raw);
    match change {
        ProtocolChange::Native(name,on)=>{if on {if !native.iter().any(|n|n==name){native.push(name.into());}}else{native.retain(|n|n!=name);}value["native"]=serde_json::json!(native);},
        ProtocolChange::Primary(name)=>{if let Some(i)=native.iter().position(|n|n==name){let first=native.remove(i);native.insert(0,first);value["native"]=serde_json::json!(native);}},
        ProtocolChange::Flag(name,on)=>{value[name]=serde_json::json!(on);},
    }
    value.to_string()
}

/// 上游清单一次最多显示这么多行（真有上游报上千个模型，全塞进 DOM 会卡）。
const SHOW_LIMIT: usize = 200;

/// 弹窗三段的名字（`tab` 信号里存的就是这几个字面量）。
const TAB_BASIC: &str = "basic";
const TAB_HEADERS: &str = "headers";
const TAB_MODELS: &str = "models";

fn catalog_model_kind<'a>(m: &'a UpstreamModel, known: &'a [crate::model::NameRoute]) -> &'a str {
    let kind = m
        .kind
        .as_deref()
        .filter(|k| !k.is_empty())
        .or_else(|| {
            known
                .iter()
                .find(|r| tokengo_shared::same_model_name(&r.name, &m.id))
                .map(|r| r.kind.as_str())
        })
        .unwrap_or("");
    match kind {
        "chat" | "embeddings" | "rerank" | "image" | "audio" | "video" => kind,
        _ => "unknown",
    }
}

/// 按关键字过滤上游报的模型名（大小写不敏感），最多取 `limit` 个。
pub(crate) fn filter_catalog(
    all: &[UpstreamModel],
    filter: &str,
    limit: usize,
) -> Vec<UpstreamModel> {
    let needle = filter.trim().to_lowercase();
    all.iter()
        .filter(|m| needle.is_empty() || m.id.to_lowercase().contains(&needle))
        .take(limit)
        .cloned()
        .collect()
}

/// 表里「客户端名字 = client」的那一条映射。
pub(crate) fn mapping_for<'a>(rows: &'a [ModelPair], client: &str) -> Option<&'a ModelPair> {
    rows.iter().find(|m| m.model.trim() == client.trim())
}

/// 此连接的映射存在且启用时勾选；停用映射仍保留配置。
pub(crate) fn is_in_use(rows: &[ModelPair], client: &str) -> bool {
    mapping_for(rows, client).is_some_and(|m| m.enabled)
}

/// 加一条映射：客户端名字 = `name`，上游同名（上游那栏留空 = 同名发出去）。
/// 已停用则重新启用并保留配置；已经启用或名称为空则不变。
pub(crate) fn add_mapping(rows: &mut Vec<ModelPair>, name: &str) -> bool {
    let name = name.trim();
    if name.is_empty() || is_in_use(rows, name) {
        return false;
    }
    if let Some(m) = rows.iter_mut().find(|m| m.model.trim() == name) {
        m.enabled = true;
        return true;
    }
    rows.push(ModelPair {
        model: name.to_string(),
        enabled: true,
        reasoning: None,
        upstream: None,
        // 刚加进来的名字**不许猜能力**：要标能看图得点这一条的「测一下能不能看图」。
        vision: false,
        // 要丢的字段也一样不许猜：默认一个字段都不丢。
        drop_fields: String::new(),
    });
    true
}

/// 批量加（「全选当前显示的」）。回真正加了几条。
pub(crate) fn add_many(rows: &mut Vec<ModelPair>, names: &[String]) -> usize {
    let mut n = 0;
    for name in names {
        if add_mapping(rows, name) {
            n += 1;
        }
    }
    n
}

/// Disable a mapping without losing its source alias or capability settings.
pub(crate) fn disable_mapping(rows: &mut [ModelPair], client: &str) -> usize {
    if let Some(m) = rows
        .iter_mut()
        .find(|m| m.model.trim() == client.trim() && m.enabled)
    {
        m.enabled = false;
        1
    } else {
        0
    }
}

/// 删掉「客户端名字 = client」的映射，回删了几条。
#[cfg(test)]
pub(crate) fn drop_mapping(rows: &mut Vec<ModelPair>, client: &str) -> usize {
    let before = rows.len();
    rows.retain(|m| m.model.trim() != client.trim());
    before - rows.len()
}

/// 这一条额外配过东西吗（能看图 / 要丢的字段）—— 取消勾选前要提醒一句，
/// 不然"顺手把配置删掉了"看不出来。
pub(crate) fn mapping_has_config(rows: &[ModelPair], client: &str) -> bool {
    mapping_for(rows, client)
        .map(|m| m.vision || !m.drop_fields.trim().is_empty())
        .unwrap_or(false)
}

/// 同一个客户端名字出现两次的名字（保存前拦下来：一个名字只能有一条映射）。
pub(crate) fn duplicate_client_names(rows: &[ModelPair]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut dup: Vec<String> = Vec::new();
    for m in rows {
        let n = m.model.trim().to_string();
        if n.is_empty() {
            continue;
        }
        if seen.contains(&n) {
            if !dup.contains(&n) {
                dup.push(n);
            }
        } else {
            seen.push(n);
        }
    }
    dup
}

fn parse_cap(text: &str) -> Result<u32, &'static str> {
    text.trim().parse::<u32>().map_err(|_| "并发数应为 0 至 4294967295 的整数，0 表示不限。")
}

/// 表单 → 要提交的映射表：两头空白去掉、空名字的行丢掉，并如实回报丢了几条。
pub(crate) fn mappings_to_save(rows: &[ModelPair]) -> (Vec<ModelPair>, usize) {
    let mut out: Vec<ModelPair> = Vec::new();
    let mut skipped = 0usize;
    for m in rows {
        let client = m.model.trim();
        if client.is_empty() {
            skipped += 1;
            continue;
        }
        let upstream = m
            .upstream
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty())
            .map(str::to_string);
        out.push(ModelPair {
            model: client.to_string(),
            enabled: m.enabled,
            reasoning: m.reasoning.clone(),
            upstream,
            vision: m.vision,
            drop_fields: m.drop_fields.clone(),
        });
    }
    (out, skipped)
}

/// 编辑表单的状态。
#[derive(Debug, Clone, PartialEq)]
enum Form {
    /// 没在编辑
    Closed,
    /// 新建
    New,
    /// 改已存在的渠道
    Edit(i64),
}

#[component]
pub fn Channels(ctx: Ctx) -> impl IntoView {
    view! {<super::provider_channels::Providers ctx=ctx/>}
}

#[component]
pub fn Connections(
    ctx: Ctx,
    #[prop(optional)] provider_id: Option<i64>,
    #[prop(optional)] on_changed: Option<Callback<()>>,
    #[prop(optional)] providers: Vec<crate::provider_api::Provider>,
) -> impl IntoView {
    let all_providers = StoredValue::new(providers);
    let rows = RwSignal::new(Vec::<Channel>::new());
    let credential_labels=RwSignal::new(std::collections::BTreeMap::<i64,String>::new());
    let credential_states=RwSignal::new(std::collections::BTreeMap::<i64,bool>::new());
    if let Some(provider_id)=provider_id {leptos::task::spawn_local(async move {
        match crate::admin_api::request("GET",&format!("/api/providers/{provider_id}/credentials"),None).await {
            Ok(v)=>{let mut names=std::collections::BTreeMap::new();let mut states=std::collections::BTreeMap::new();for (position,row) in crate::admin_api::rows(&v,"credentials").iter().enumerate(){let label=crate::provider_api::credential_label(row,position);if let Some(ids)=row["source_ids"].as_array(){for id in ids {if let Some(id)=id.as_i64(){names.insert(id,label.clone());states.insert(id,row["enabled"]==true);}}}}credential_labels.set(names);credential_states.set(states);},
            Err(e)=>ctx.note_err(&e),
        }
    });}

    let err = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let form = RwSignal::new(Form::Closed);
    let editor_open = RwSignal::new(false);
    let mutating = RwSignal::new(false);
    let mutation_error = RwSignal::new(String::new());
    Effect::new(move |_| { if !editor_open.get() { form.set(Form::Closed); } });
    let probe_kind = RwSignal::new("chat".to_string());
    let probe_models = RwSignal::new(std::collections::BTreeMap::<i64,String>::new());
    let probe_busy = RwSignal::new(false);
    let probe_msg = RwSignal::new(None::<(i64, String, bool)>);

    // 弹窗停在哪一段
    let tab = RwSignal::new(TAB_BASIC.to_string());

    // 「拉取上游模型清单」的状态
    let pulled = RwSignal::new(Vec::<UpstreamModel>::new());
    let pull_msg = RwSignal::new(None::<(String, bool)>);
    let pulling = RwSignal::new(false);
    // 上次问到上游清单是什么时候（毫秒；0 = 从来没问过）。
    // 打开弹窗先读库把它显示出来 —— 不用为了看一眼清单又去骚扰一次上游。
    let cat_at = RwSignal::new(0i64);
    let pull_filter = RwSignal::new(String::new());
    let catalog_kind = RwSignal::new("all".to_string());
    let known_kinds = RwSignal::new(Vec::<crate::model::NameRoute>::new());
    leptos::task::spawn_local(async move {
        if let Ok(r) = api::model_routes().await {
            known_kinds.set(r.models);
        }
    });
    let visible_catalog = move || {
        let known = known_kinds.get();
        let selected = catalog_kind.get();
        pulled
            .get()
            .into_iter()
            .filter(|m| selected == "all" || catalog_model_kind(m, &known) == selected)
            .collect::<Vec<_>>()
    };
    // 「加一个自己的名字」输入框里正打着的字
    // 模型那一段的结构变化（勾/取消/加/删/拉到清单）后 +1 —— 只有它会重排那一列。
    // **打字不重排**，否则正在输入的框会丢焦点。
    let new_alias = RwSignal::new(String::new());
    let mver = RwSignal::new(0u32);
    // 哪一条的「详情」摊开了（键 = 客户端名字）
    let m_open = RwSignal::new(None::<String>);

    // 「测一下能不能看图」的状态：(渠道 id, 给人看的结果, 好不好)
    let vt_msg = RwSignal::new(None::<(i64, String, String, bool)>);
    let vt_busy = RwSignal::new(None::<i64>);

    // 表单字段
    let f_name = RwSignal::new(String::new());
    let f_url = RwSignal::new(String::new());
    let f_enabled = RwSignal::new(true);
    let f_key = RwSignal::new(String::new());
    let f_key_note = RwSignal::new("");
    let f_headers = RwSignal::new(Vec::<HeaderPair>::new());
    let f_models = RwSignal::new(Vec::<ModelPair>::new());
    // 这条渠道的非流式响应要不要剥壳（cline.bot 那种 `{"data": {…}, "success": true}`）
    let f_unwrap = RwSignal::new(false);
    let f_protocols = RwSignal::new(String::from(
        r#"{"native":["chat"],"allow_conversion":false}"#,
    ));
    let protocol_error = RwSignal::new(String::new());
    // 这条渠道「同时最多几发」：0 = 不限。填了就在网关门口排队/换渠道，
    // 免得一次铺开几十发把上游那把 key 打成 429（上游多数是按凭据限并发的）。
    let f_cap = RwSignal::new(0u32);
    // 输入框是文本，提交时再解析成数字（RwSignal<String> 免得打字时被反复 parse 打断）
    let f_cap_text = RwSignal::new("0".to_string());
    // 表单行的重绘开关：只有加/删行才 +1。**打字时不重绘**，否则输入框会丢焦点。
    let form_ver = RwSignal::new(0u32);

    // 重新进表单：清掉上一次拉的清单，免得看着像这条渠道的
    // A reopened editor for the same channel is a different draft.
    let editor_generation = RwSignal::new(0u64);
    let catalog_generation = RwSignal::new(0u64);
    let reset_pull = move || {
        editor_generation.update(|n| *n += 1);
        catalog_generation.update(|n| *n += 1);
        pulling.set(false);
        vt_busy.set(None);
        vt_msg.set(None);
        mutation_error.set(String::new());
        new_alias.set(String::new());
        catalog_kind.set("all".into());
        pulled.set(Vec::new());
        cat_at.set(0);
        pull_msg.set(None);
        pull_filter.set(String::new());
        m_open.set(None);
        mver.update(|v| *v += 1);
    };

    let reload = move || {
        busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match api::channels().await {
                Ok(v) => {
                    rows.set(v);
                    err.set(None);
                }
                Err(e) => {
                    ctx.note_err(&e);
                    err.set(Some(e.message));
                }
            }
            busy.set(false);
        });
    };
    reload();
    let membership_changed = Callback::new(move |()| {
        reload();
        if let Some(cb) = on_changed {
            cb.run(());
        }
    });

    let open_new = move |_| {
        f_name.set(String::new());
        f_url.set(String::new());
        f_enabled.set(true);
        f_key.set(String::new());
        f_key_note.set("新建时要填密钥；留空表示这条渠道没有密钥。");
        f_headers.set(Vec::new());
        f_models.set(Vec::new());
        f_unwrap.set(false);
        f_protocols.set(String::from(
            r#"{"native":["chat"],"allow_conversion":false}"#,
        ));
        protocol_error.set(String::new());
        f_cap.set(0);
        f_cap_text.set("0".to_string());
        reset_pull();
        form_ver.update(|v| *v += 1);
        tab.set(TAB_BASIC.to_string());
        form.set(Form::New);editor_open.set(true);
    };

    let open_edit = move |l: Channel| {
        f_name.set(l.name.clone());
        f_url.set(l.base_url.clone());
        f_enabled.set(l.enabled);
        f_key.set(String::new());
        f_key_note.set(if l.has_secret {
            "留空 = 沿用已存的密钥；要清掉请点「清空密钥」。"
        } else {
            "这条渠道现在没有密钥。"
        });
        f_headers.set(l.headers.clone());
        f_models.set(l.models.clone());
        f_unwrap.set(l.unwrap_envelope);
        f_protocols.set(crate::admin_api::pretty(&l.protocols.unwrap_or_else(
            || serde_json::json!({"native":["chat"],"allow_conversion":false}),
        )));
        protocol_error.set(String::new());
        f_cap.set(l.max_concurrent);
        f_cap_text.set(l.max_concurrent.to_string());
        reset_pull();
        form_ver.update(|v| *v += 1);
        // 编辑已有渠道：直接停在「模型」那一栏 —— 这一栏才是「挑这条渠道认哪些名字、
        // 去上游拉清单」的地方，停在「基本信息」会让人以为没处可拉（用户实测反馈过）。
        tab.set(TAB_MODELS.to_string());
        form.set(Form::Edit(l.id));editor_open.set(true);
        // 打开就把它**上次问到**的清单读出来（读库，不联网）：省一次上游请求
        // （有的上游要花钱、有限流），也让人一眼看见「上次问到几点」。
        // 要刷新得点上面那个按钮 —— 面板不替你偷偷问上游。
        let id = l.id;
        let generation = catalog_generation.get_untracked();
        wasm_bindgen_futures::spawn_local(async move {
            let Ok(r) = api::channel_catalog(id).await else {
                return;
            };
            if catalog_generation.try_get_untracked()!=Some(generation)
                || form.try_get_untracked()!=Some(Form::Edit(id)) {
                return; // 这期间又打开了别的渠道/新表单，别把它的界面覆盖掉
            }
            cat_at.set(r.fetched_at);
            pulled.set(if r.info.is_empty() {
                r.models
                    .into_iter()
                    .map(|id| UpstreamModel {
                        id,
                        ..Default::default()
                    })
                    .collect()
            } else {
                r.info
            });
            mver.update(|v| *v += 1);
        });
    };

    let save = move |_| {
        if mutating.get_untracked(){return;}
        mutation_error.set(String::new());
        let name = f_name.get_untracked().trim().to_string();
        let url = f_url.get_untracked().trim().to_string();
        if name.is_empty() || url.is_empty() {
            mutation_error.set("名称和接口地址都得填".into());ctx.say("名称和接口地址都得填");
            return;
        }
        let dup = duplicate_client_names(&f_models.get_untracked());
        if !dup.is_empty() {
            ctx.say(format!(
                "一个客户端名字只能有一条：「{}」出现了两次，改掉再保存",
                dup.join("」「")
            ));
            return;
        }
        let key = f_key.get_untracked();
        let id = match form.get_untracked() {
            Form::Edit(i) => Some(i),
            _ => None,
        };
        let headers = f_headers.get_untracked();
        let (models, skipped) = mappings_to_save(&f_models.get_untracked());
        let enabled = f_enabled.get_untracked();
        let unwrap = f_unwrap.get_untracked();
        let cap = match parse_cap(&f_cap_text.get_untracked()) {
            Ok(cap) => cap,
            Err(message) => {
                tab.set(TAB_BASIC.into());
                mutation_error.set(message.into());
                return;
            }
        };
        let protocols = match crate::admin_api::protocols(&f_protocols.get_untracked()) {
            Ok(v) => v,
            Err(e) => {
                protocol_error.set(e);
                tab.set(TAB_BASIC.to_string());
                return;
            }
        };
        protocol_error.set(String::new());
        // 编辑时留空 = 不改（传 None）；新建时空 = 这条渠道没密钥（也传 None，后端一样）
        let key_arg = if key.trim().is_empty() {
            None
        } else {
            Some(key)
        };

        mutating.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match api::save_channel(
                id,
                &name,
                &url,
                enabled,
                unwrap,
                cap,
                key_arg.as_deref(),
                &headers,
                &models,
                &protocols,
            )
            .await
            {
                Ok(new_id) => {
                    let tail = if skipped > 0 {
                        format!("（有 {skipped} 条没填客户端名字，没存）")
                    } else {
                        String::new()
                    };
                    // v0.11.0 起「勾上就能用」：勾了就出现在「模型」页、客户端马上能打这个名字。
                    // 没有第二层（模型组）要建，所以这里保存完就完事。
                    let made_note = String::new();
                    match new_id {
                        // 新建：**表单不关**，直接切成"编辑这条新渠道"并跳到「模型」那一段 ——
                        // 这样能马上用它的 URL/密钥去问上游有哪些模型，不用先关再点编辑
                        Some(i) => {
                            form.set(Form::Edit(i));
                            f_headers.update(|v| {
                                for h in v {
                                    h.original_name = Some(h.name.clone());
                                    h.action = Some("keep".into());
                                    h.value.clear();
                                }
                            });
                            f_key.set(String::new());
                            f_key_note.set("留空 = 沿用已存的密钥；要清掉请点「清空密钥」。");
                            tab.set(TAB_MODELS.to_string());
                            if provider_id.is_some() {
                                if let Err(e) = crate::provider_api::assign(i, provider_id).await {
                                    ctx.say(format!(
                                        "连接已建立但归属保存失败：{}；请在未分组连接中重试",
                                        e.message
                                    ));
                                    reload();
                                    if let Some(cb) = on_changed {
                                        cb.run(());
                                    }
                                    mutating.set(false);return;
                                }
                            }
                            ctx.say(format!(
                                "连接已新建{tail}{made_note} —— 接着点「获取上游模型」"
                            ));
                        }
                        None => {
                            form.set(Form::Closed);editor_open.set(false);
                            ctx.say(format!("连接已保存{tail}{made_note}"));
                        }
                    }
                    reload();
                    if let Some(cb) = on_changed {
                        cb.run(());
                    }
                }
                Err(e) => {
                    ctx.note_err(&e);
                    mutation_error.set(format!("保存失败：{}",e.message));ctx.say(format!("保存失败：{}", e.message));
                }
            }
            mutating.set(false);
        });
    };

    let clear_key = move |_| {
        if mutating.get_untracked(){return;}
        if !web_sys::window().and_then(|w|w.confirm_with_message("只清空此连接已保存的上游密钥？其他修改不会提交。使用它的模型调用可能立即失败。此操作无法恢复原密钥。").ok()).unwrap_or(false){return;}
        mutation_error.set(String::new());
        let Form::Edit(id) = form.get_untracked() else {
            return;
        };
        mutating.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match api::call("DELETE", &format!("/api/channels/{id}/secret"), None).await {
                Ok(_) => {
                    f_key.set(String::new());
                    f_key_note.set("已清空这条渠道的密钥。");
                    ctx.say("密钥已清空");
                    reload();
                    if let Some(cb) = on_changed {
                        cb.run(());
                    }
                }
                Err(e) => {
                    ctx.note_err(&e);
                    mutation_error.set(format!("清空失败：{}",e.message));ctx.say(format!("清空失败：{}", e.message));
                }
            }
            mutating.set(false);
        });
    };

    // 上移 / 下移一位。顺序全站只有一份（`channels.priority`）：一个模型名下先试哪条、
    // 「模型」页上显示的顺序，都跟着它走 —— 所以只在「渠道」页调。
    let move_one = move |l: Channel, up: bool| {
        if busy.get_untracked(){return;}
        busy.set(true);
        wasm_bindgen_futures::spawn_local(async move {
            match api::move_channel(l.id, up).await {
                Ok(()) => {
                    reload();
                    if let Some(cb) = on_changed {
                        cb.run(());
                    }
                }
                Err(e) => {
                    ctx.note_err(&e);
                    busy.set(false);
                    ctx.say(format!("挪不动：{}", e.message));
                }
            }
        });
    };

    let remove = move |l: Channel| {
        let ok = web_sys::window()
            .and_then(|w| w.confirm_with_message(&format!("确定删除上游接入「{}」？将清理其模型映射、相关授权和策略引用；若这是 Key 的最后一个接入，也会删除该 Key。调用与账务历史保留。", l.name)).ok())
            .unwrap_or(false);
        if !ok {
            return;
        }
        wasm_bindgen_futures::spawn_local(async move {
            match api::delete_channel(l.id).await {
                Ok(()) => {
                    ctx.say("连接已删除");
                    reload();
                    if let Some(cb) = on_changed {
                        cb.run(());
                    }
                }
                Err(e) => {
                    ctx.note_err(&e);
                    err.set(Some(format!(
                        "删除被阻止：{}。可以先停用此连接，保留原ID与历史。",
                        e.message
                    )));
                    ctx.say(format!("删除失败：{}", e.message));
                }
            }
        });
    };

    // 一键启用/停用：卡片右上角那个开关点的就是它。只改这一列，密钥/请求头/模型名都不碰。
    let toggle_enabled = move |l: Channel| {
        let want = !l.enabled;
        let (id, name) = (l.id, l.name.clone());
        wasm_bindgen_futures::spawn_local(async move {
            match api::set_channel_enabled(id, want).await {
                Ok(()) => {
                    ctx.say(if want {
                        format!("渠道「{name}」已启用")
                    } else {
                        format!("渠道「{name}」已停用 —— 不会再往这家上游发请求")
                    });
                    reload();
                    if let Some(cb) = on_changed {
                        cb.run(());
                    }
                }
                Err(e) => {
                    ctx.note_err(&e);
                    ctx.say(format!(
                        "{}没成功：{}",
                        if want { "启用" } else { "停用" },
                        e.message
                    ));
                }
            }
        });
    };

    let probe = move |l: Channel| {
        if probe_busy.get_untracked(){return;}
        let kind = probe_kind.get_untracked();
        let model=probe_models.get_untracked().get(&l.id).cloned().unwrap_or_default();
        if model.is_empty(){probe_msg.set(Some((l.id,"请先选择需要测试的模型。".into(),false)));return;}
        probe_busy.set(true);
        probe_msg.set(Some((l.id, "正在真发一个请求…".into(), true)));
        wasm_bindgen_futures::spawn_local(async move {
            match api::probe_channel(l.id, &kind, &model).await {
                Ok(r) => {
                    let mut s = String::new();
                    s.push_str(if r.ok { "本次测试成功" } else { "本次测试失败" });
                    if let Some(m) = &r.model_sent {
                        s.push_str(&format!("；上游模型： {m}"));
                    }
                    if let Some(code) = r.http_status {
                        s.push_str(&format!("；HTTP {code}"));
                    }
                    if let Some(ms) = r.latency_ms {
                        s.push_str(&format!("；{}", fmt::dur(ms)));
                    }
                    if !r.has_secret {
                        s.push_str("；注意：这条渠道没配密钥");
                    }
                    if !r.ok {match r.http_status {Some(400)=>s.push_str("；请核对所选模型、协议和请求参数，不能据此判断 Key 已停服"),Some(429)=>s.push_str("；上游限流或额度限制，请检查供应方的速率与余额；不能据此判断 Key 已停服"),_=>{}}}
                    if let Some(n) = &r.note {
                        // 成功时 note 就是"通了"，前面已经写过一次，别重复
                        if !(r.ok && n == "通了") {
                            s.push_str(&format!("；{n}"));
                        }
                    }
                    probe_msg.set(Some((l.id, s, r.ok)));
                }
                Err(e) => {
                    ctx.note_err(&e);
                    probe_msg.set(Some((l.id, format!("测不了：{}", e.message), false)));
                }
            }
            probe_busy.set(false);
        });
    };

    // 「测一下能不能看图」：给这一条真发一张带图的小请求，看这条渠道认不认得出来。
    //
    // 为什么要真发：我们不像上游 FreeLLMAPI 那样有一份带能力标记的目录
    // （本项目的上游全是自己加的），而"名字里带 vl"这种推断经常错。
    // 测通了我们顺手把这行标上（服务端的 apply），界面上勾也随之亮起。
    let vision_test = move |(channel_id, model, upstream): (i64, String, String)| {
        if model.trim().is_empty() {
            ctx.say("这一条没有客户端名字，先填上再测");
            return;
        }
        let generation = editor_generation.get_untracked();
        vt_busy.set(Some(channel_id));
        vt_msg.set(Some((
            channel_id, model.clone(),
            format!("正在给「{model}」真发一张图（问它左上角是什么颜色）…"),
            true,
        )));
        wasm_bindgen_futures::spawn_local(async move {
            let up = upstream.trim().to_string();
            let up_arg = if up.is_empty() {
                None
            } else {
                Some(up.as_str())
            };
            let result = api::vision_test(channel_id, &model, up_arg).await;
            if editor_generation.try_get_untracked()!=Some(generation)
                || form.try_get_untracked()!=Some(Form::Edit(channel_id)) {return;}
            match result {
                Ok(r) => {
                    vt_busy.set(None);
                    let mut s = if r.ok {
                        "能看图".to_string()
                    } else {
                        "没测出来".to_string()
                    };
                    if let Some(m) = &r.model_sent {
                        s.push_str(&format!("；发给上游的是 {m}"));
                    }
                    if let Some(code) = r.http_status {
                        s.push_str(&format!("；HTTP {code}"));
                    }
                    if let Some(ms) = r.latency_ms {
                        s.push_str(&format!("；{}", fmt::dur(ms)));
                    }
                    if r.retried_with_more_tokens {
                        s.push_str("；第一次给的额度不够、回复被截断，已给更多额度重问过");
                    } else if !r.ok {
                        if let Some(t) = r.max_tokens {
                            s.push_str(&format!("；这次给了 {t} 输出额度"));
                        }
                    }
                    if let Some(reply) = r.reply.as_deref().filter(|x| !x.trim().is_empty()) {
                        s.push_str(&format!("；它回的话「{reply}」"));
                    }
                    if let Some(n) = &r.note {
                        s.push_str(&format!("；{n}"));
                    }
                    if r.ok {
                        // 实测通过就是通过 —— 先在屏幕上勾上。服务端能顺手落库就落
                        // （applied）；没落（比如这一条还没保存过）也要说清楚差哪一步，
                        // 别让人以为已经记下了。
                        f_models.update(|v| {
                            if let Some(x) = v.iter_mut().find(|x| x.model.trim() == model.trim()) {
                                x.vision = true;
                            }
                        });
                        if r.applied {
                            s.push_str("；已顺手勾上「能看图」");
                        } else {
                            s.push_str(
                                "；先在屏幕上勾上了「能看图」—— 这一条还没存过，点「保存」写进网关",
                            );
                        }
                    }
                    vt_msg.set(Some((channel_id, model, s, r.ok)));
                }
                Err(e) => {
                    vt_busy.set(None);
                    ctx.note_err(&e);
                    vt_msg.set(Some((channel_id, model, format!("测不了：{}", e.message), false)));
                }
            }
        });
    };

    // 拉这条渠道的上游模型清单：真打一次 GET /v1/models，连名字带说明一起拿回来。
    let pull = move |_| {
        let Form::Edit(id) = form.get_untracked() else {
            ctx.say("这条渠道还没保存：先点「保存」，再用它自己的 URL 和密钥去问上游");
            return;
        };
        catalog_generation.update(|n| *n += 1);
        let generation = catalog_generation.get_untracked();
        pulling.set(true);
        pull_msg.set(Some(("正在问上游要模型清单…".into(), true)));
        wasm_bindgen_futures::spawn_local(async move {
            let result = api::refresh_channel_metadata(id).await;
            if catalog_generation.try_get_untracked()!=Some(generation)
                || form.try_get_untracked()!=Some(Form::Edit(id)) {return;}
            match result {
                Ok(r) => {
                    pulling.set(false);
                    let mut s = if r.ok {
                        format!("已获取 {} 个模型", r.count)
                    } else {
                        "获取失败".into()
                    };
                    if r.ok {
                        cat_at.set(r.fetched_at);
                        if let Some(ms) = r.latency_ms {
                            s.push_str(&format!(" · {}", fmt::dur(ms)));
                        }
                        if !r.added.is_empty() || !r.removed.is_empty() {
                            s.push_str(&format!(
                                " · 新增 {} / 减少 {}",
                                r.added.len(),
                                r.removed.len()
                            ));
                        }
                    } else {
                        if let Some(code) = r.http_status {
                            s.push_str(&format!(" · HTTP {code}"));
                        }
                        if let Some(note) = &r.note {
                            s.push_str(&format!("：{note}"));
                        }
                    }
                    pull_msg.set(Some((s, r.ok)));
                    pull_filter.set(String::new());
                    // 勾选状态**不用重置**：它就是模型表里那几条映射。
                    // 拉清单只换"能看见什么"（上游报的名字 + 说明）。
                    pulled.set(if r.info.is_empty() {
                        r.models
                            .into_iter()
                            .map(|id| UpstreamModel {
                                id,
                                ..Default::default()
                            })
                            .collect()
                    } else {
                        r.info
                    });
                    mver.update(|v| *v += 1);
                }
                Err(e) => {
                    pulling.set(false);
                    ctx.note_err(&e);
                    pull_msg.set(Some((format!("拉不了：{}", e.message), false)));
                }
            }
        });
    };

    // 「全选当前显示的」：把清单里现在显示的那些名字都加进模型表。
    let select_shown = move |_| {
        let names: Vec<String> =
            filter_catalog(&visible_catalog(), &pull_filter.get_untracked(), SHOW_LIMIT)
                .into_iter()
                .map(|m| m.id)
                .collect();
        if names.is_empty() {
            ctx.say("现在没有可勾的名字");
            return;
        }
        let added = {
            let mut v = f_models.get_untracked();
            let n = add_many(&mut v, &names);
            f_models.set(v);
            n
        };
        mver.update(|v| *v += 1);
        if added == 0 {
            ctx.say("现在显示的名字都已经在用着");
        } else {
            ctx.say(format!(
                "加了 {added} 条 —— 要改上游实际叫的名字，点那一条的「详情」"
            ));
        }
    };

    // 「取消当前显示的勾选」：只动清单里这次报的、现在显示着的那些。
    let unselect_shown = move |_| {
        let names: Vec<String> =
            filter_catalog(&visible_catalog(), &pull_filter.get_untracked(), SHOW_LIMIT)
                .into_iter()
                .map(|m| m.id)
                .collect();
        let mut removed = 0usize;
        {
            let mut v = f_models.get_untracked();
            for n in &names {
                removed += disable_mapping(&mut v, n);
            }
            f_models.set(v);
        }
        mver.update(|v| *v += 1);
        if removed == 0 {
            ctx.say("现在显示的名字本来就没在用");
        } else {
            ctx.say(format!(
                "取消了 {removed} 条（这些模型在此连接停用，配置保留）"
            ));
        }
    };

    view! {
        <div class="page provider-diagnostics">
            <PageHead
                title="上游接入"
                desc="按 Key 与 API 地址检查接入、编辑自定义上游请求头，以及调整服务商分组。"
            >
                <>
                    <button type="button" class="primary" on:click=open_new>"新建上游接入"</button>
                    <button type="button" class="ghost" disabled=move || busy.get() on:click=move |_| reload()>
                        {move || if busy.get() { "刷新中…" } else { "刷新" }}
                    </button>
                </>
            </PageHead>

            <div class="toolbar">
                <span class="seg">
                    <span class="seg-label">"「测一下」发的是"</span>
                    <button type="button"
                        class="chip"
                        class:active=move || probe_kind.get() == "chat"
                        on:click=move |_| probe_kind.set("chat".into())
                    >
                        "对话请求"
                    </button>
                    <button type="button"
                        class="chip"
                        class:active=move || probe_kind.get() == "embeddings"
                        on:click=move |_| probe_kind.set("embeddings".into())
                    >
                        "向量请求"
                    </button>
                </span>
            </div>

            {move || err.get().map(|e| view! { <div class="banner bad">{e}</div> })}

            <div class="chan-list">
                {move || {
                    let v = rows.get();
                    if !v.iter().any(|c|c.provider_id==provider_id) {
                        return view! {
                            <div class="empty">
                                <p>"此服务商还没有连接。"</p>
                                <p>"点击“添加上游接入”填写地址和凭据，再选择可用模型。"</p>
                            </div>
                        }.into_any();
                    }
                    let total = v.len();
                    let names=v.iter().map(|c|format!("{} · {}",c.provider_name.as_deref().unwrap_or("未分组"),c.name)).collect::<Vec<_>>();
                    v.into_iter()
                        .enumerate()
                        .filter(|(_,c)|c.provider_id==provider_id)
                        .map(|(idx, l)| {
                            let up_title=idx.checked_sub(1).map(|i|format!("全局上移，与 {} 交换",names[i])).unwrap_or_else(||"已是全局第一位".into());
                            let down_title=names.get(idx+1).map(|n|format!("全局下移，与 {n} 交换")).unwrap_or_else(||"已是全局最后一位".into());
                            let display_name=credential_labels.get().get(&l.id).cloned().unwrap_or_else(||"上游接入".into());
                            let key_enabled=credential_states.get().get(&l.id).copied();
                            let l2 = l.clone();
                            let l3 = l.clone();
                            let l4 = l.clone();
                            let l_headers = l.clone();
                            let probe_id=l.id;
                            let probe_options=l.models.iter().filter(|m|m.enabled).map(|m|m.model.clone()).collect::<Vec<_>>();
                            let l_up = l.clone();
                            let l_down = l.clone();
                            let first_one = idx == 0;
                            let last_one = idx + 1 == total;
                            let (pid, pmsg, pok) = probe_msg
                                .get()
                                .map(|(i, m, ok)| (Some(i), m, ok))
                                .unwrap_or((None, String::new(), false));
                            let show_probe = pid == Some(l.id) && !pmsg.is_empty();
                            // 摘要跟路由口径一致（严格白名单）：只认勾上的那些；一个都没勾 =
                            // 这条渠道现在什么都不能用。
                            let enabled_models=l.models.iter().filter(|m|m.enabled).count();
                            let model_txt=if l.models.is_empty(){"未配置模型".to_string()}else{format!("{} 个启用 / {} 个已配置",enabled_models,l.models.len())};
                            view! {
                                <div class="chan-card">
                                    <div class="chan-head">
                                        <span class="chan-id">
                                            {format!("全局顺序 {} / {}",idx+1,total)}
                                        </span>
                                        <b class="chan-name">{display_name}</b>{key_enabled.map(|enabled|view!{<span class=if enabled{"tag ok"}else{"tag warn"}>{if enabled{"Key 已启用"}else{"Key 已停用"}}</span>})}{(!l.account_status.is_empty()).then(||view!{<span class="tag warn">{l.account_status.clone()}</span>})}
                                        <span class="spacer"></span>
                                        {
                                            let (cls, tip) = if l.enabled {
                                                ("switch on", "停用此 API 接入；Key 整体启停请在管理上游 Key 中操作")
                                            } else {
                                                ("switch", "启用此 API 接入；仍受 Key、模型和渠道状态约束")
                                            };
                                            let tg = toggle_enabled.clone();
                                            let l2 = l.clone();
                                            view! {
                                                <button type="button" class=cls title=tip on:click=move |_| tg(l2.clone())>
                                                    <span class="knob"></span>
                                                    <span class="switch-text">
                                                        {if l.enabled { "接入启用" } else { "接入停用" }}
                                                    </span>
                                                </button>
                                            }
                                        }
                                    </div>
                                    <div class="chan-url">
                                        <code class="small">{l.base_url.clone()}</code>
                                    </div>
                                    <div class="chan-meta">
                                        <span>
                                            "密钥："
                                            {if l.has_secret {
                                                view! { <span class="tag ok">"有"</span> }.into_any()
                                            } else {
                                                view! { <span class="tag warn">"没有"</span> }.into_any()
                                            }}
                                        </span>
                                        <button type="button" class="ghost" title="随请求发送给上游服务的自定义 HTTP 请求头" on:click=move |_|{open_edit(l_headers.clone());tab.set(TAB_HEADERS.to_string());}>{format!("自定义上游请求头（{}）", l.headers.len())}</button>
                                        <span>{format!("模型：{model_txt}")}</span>
                                        {l.unwrap_envelope.then(|| view! {
                                            <span class="tag">"响应解包"</span>
                                        })}
                                        {(l.max_concurrent > 0).then(|| view! {
                                            <span class="tag">{format!("同时最多 {} 发", l.max_concurrent)}</span>
                                        })}
                                    </div>
                                    <div class="chan-actions">
                                        <button type="button"
                                            class="ghost"
                                            disabled=move||first_one||busy.get()
                                            aria-label=up_title.clone() title=up_title
                                            on:click=move |_| move_one(l_up.clone(), true)
                                        >
                                            "↑"
                                        </button>
                                        <button type="button"
                                            class="ghost"
                                            disabled=move||last_one||busy.get()
                                            aria-label=down_title.clone() title=down_title
                                            on:click=move |_| move_one(l_down.clone(), false)
                                        >
                                            "↓"
                                        </button>
                                        <button type="button" class="ghost" on:click=move |_| {open_edit(l2.clone());tab.set(TAB_BASIC.to_string());}>
                                            "编辑接入"
                                        </button>

                                        <button type="button" class="ghost danger" on:click=move |_| remove(l4.clone())>
                                            "删除接入"
                                        </button>
                                    </div>
                                    <div class="probe-model-select"><label for=format!("probe-model-{probe_id}")>"测试模型"</label><select id=format!("probe-model-{probe_id}") prop:value=move||probe_models.get().get(&probe_id).cloned().unwrap_or_default() on:change=move|e|probe_models.update(|m|{m.insert(probe_id,event_target_value(&e));})><option value="">"请选择已启用的模型"</option>{probe_options.into_iter().map(|m|view!{<option value=m.clone()>{m.clone()}</option>}).collect_view()}</select><button type="button" class="ghost" disabled=move||probe_busy.get() on:click=move |_|probe(l3.clone())>"测试所选模型"</button></div>
                                    <details><summary>"调整服务商分组"</summary><super::provider_channels::Assignment ctx=ctx connection=l.clone() providers=all_providers.get_value() reload=membership_changed/></details>
                                    {show_probe.then(|| view! {
                                        <div class=move || if pok { "chan-probe ok" } else { "chan-probe bad" }>
                                            {pmsg.clone()}
                                        </div>
                                    })}
                                </div>
                            }
                        })
                        .collect_view()
                        .into_any()
                }}
            </div>

            <super::ModuleDialog open=editor_open busy=mutating title="上游接入配置".to_string()>
            {move || if form.get() == Form::Closed {
                ().into_any()
            } else {
                let editing = matches!(form.get(), Form::Edit(_));
                let channel_id = match form.get() {
                    Form::Edit(i) => Some(i),
                    _ => None,
                };
                view! {
                    <div class="channel-editor">
                            <div class="channel-editor-summary">
                                <span class="muted small">
                                    {if editing { "编辑已有上游接入" } else { "新建上游接入" }}
                                    " · "
                                    {move || {
                                        let models = f_models.get().len();
                                        let headers = f_headers.get().len();
                                        format!("{models} 条模型 · {headers} 条请求头")
                                    }}
                                </span>
                            </div>

                            <div class="modal-tabs">
                                <button type="button"
                                    class="tab"
                                    class:active=move || tab.get() == TAB_BASIC
                                    on:click=move |_| tab.set(TAB_BASIC.to_string())
                                >
                                    "基本信息"
                                </button>
                                <button type="button"
                                    class="tab"
                                    class:active=move || tab.get() == TAB_HEADERS
                                    on:click=move |_| tab.set(TAB_HEADERS.to_string())
                                >
                                    "自定义上游请求头"
                                    <span class="tag muted">{move || f_headers.get().len()}</span>
                                </button>
                                <button type="button"
                                    class="tab"
                                    class:active=move || tab.get() == TAB_MODELS
                                    on:click=move |_| tab.set(TAB_MODELS.to_string())
                                >
                                    "模型"
                                    <span class="tag muted">{move || f_models.get().len()}</span>
                                </button>
                            </div>

                            <div class="modal-body">
                                // ———————— 基本信息 ————————
                                {move || if tab.get() != TAB_BASIC {
                                    ().into_any()
                                } else {
                                    view! {
                                        <p class="muted small">
                                            "这条渠道认哪些模型、怎么去上游拉清单，都在上面「模型」那一栏里。"
                                        </p>
                                        <div class="form-grid">
                                            <label>"连接标识"</label>
                                            <input type="text" prop:value=f_name placeholder="如：官方 Responses 连接"
                                                on:input=move |ev| f_name.set(event_target_value(&ev)) />
                                            <label>"接口地址"</label>
                                            <input type="text" prop:value=f_url
                                                placeholder="如：https://api.siliconflow.cn/v1"
                                                on:input=move |ev| f_url.set(event_target_value(&ev)) />
                                            <label>"密钥"</label>
                                            <div>
                                                <input type="password" prop:value=f_key
                                                    on:input=move |ev| f_key.set(event_target_value(&ev)) />
                                                <div class="muted small">{move || f_key_note.get()}</div>
                                            </div>
                                            <label>"启用"</label>
                                            <div>
                                                <input type="checkbox" prop:checked=f_enabled
                                                    on:change=move |ev| f_enabled.set(event_target_checked(&ev)) />
                                                <span class="muted small">"停用后不会再往这家上游发请求"</span>
                                            </div>
                                            <label>"上游原生协议"</label>
                                            <div class="account-form" aria-describedby="channel-protocol-help channel-protocol-error">
                                                <div class="account-actions">{[("chat","Chat Completions"),("responses","Responses"),("messages","Anthropic Messages")].into_iter().map(|(name,label)|view!{<label class="account-check"><input type="checkbox" prop:checked=move||protocol_names(&f_protocols.get()).iter().any(|n|n==name) disabled=move||mutating.get()||(name=="chat"&&protocol_flag(&f_protocols.get(),"native_input_audio")) on:change=move|e|{let on=event_target_checked(&e);f_protocols.update(|raw|*raw=edit_protocol(raw,ProtocolChange::Native(name,on)));}/>{label}</label>}).collect_view()}</div>
                                                <label class="account-field"><span>"转换时优先使用的协议"</span><select disabled=move||mutating.get()||protocol_names(&f_protocols.get()).is_empty() prop:value=move||protocol_names(&f_protocols.get()).first().cloned().unwrap_or_default() on:change=move|e|{let name=event_target_value(&e);f_protocols.update(|raw|*raw=edit_protocol(raw,ProtocolChange::Primary(&name)));}>{move||protocol_names(&f_protocols.get()).into_iter().map(|name|view!{<option value=name.clone()>{name.clone()}</option>}).collect_view()}</select></label>
                                                <label class="account-check"><input type="checkbox" disabled=move||mutating.get() prop:checked=move||protocol_flag(&f_protocols.get(),"allow_conversion") on:change=move|e|{let on=event_target_checked(&e);f_protocols.update(|raw|*raw=edit_protocol(raw,ProtocolChange::Flag("allow_conversion",on)));}/>"允许非原生协议转换"</label>
                                                <label class="account-check"><input type="checkbox" disabled=move||mutating.get()||!protocol_names(&f_protocols.get()).iter().any(|n|n=="chat") prop:checked=move||protocol_flag(&f_protocols.get(),"native_input_audio") on:change=move|e|{let on=event_target_checked(&e);f_protocols.update(|raw|*raw=edit_protocol(raw,ProtocolChange::Flag("native_input_audio",on)));}/>"原生 Chat 支持 WAV / MP3 输入音频"</label>
                                                <p id="channel-protocol-help" class="muted small">"至少选择一种上游实际支持的协议。客户端使用已勾选的协议时直接转发；未勾选的协议仅在允许转换时尝试转为所选优先协议，转换限于已支持的文本和函数工具。输入音频仅通过原生 Chat，并需配置最大输入上下文，不进行跨协议转换。更改协议会使已有绑定会话失效，客户端需新建会话。"</p>
                                                <p id="channel-protocol-error" role="alert">{move||protocol_error.get()}</p>
                                            </div>
                                            <label>"响应解包"</label>
                                            <div>
                                                <input type="checkbox" prop:checked=f_unwrap
                                                    on:change=move |ev| f_unwrap.set(event_target_checked(&ev)) />
                                                <span class="muted small">
                                                    "这家上游把正常回复包了一层外壳时勾上（形状是 "
                                                    <code>"{\"data\": {…}, \"success\": true}"</code>
                                                    "）。只有认得出那种形状才会剥，认不出就原样回给你。"
                                                    "正常的上游不用勾。"
                                                </span>
                                            </div>
                                            <div class="field">
                                                <label>"同时最多几发"</label>
                                                <input type="text" inputmode="numeric" prop:value=f_cap_text
                                                    on:input=move |ev| f_cap_text.set(event_target_value(&ev)) />
                                                <span class="muted small">
                                                    "0 = 不限。填了就在门口排队：这条渠道同时最多跑这么多发，"
                                                    "多出来的先去别的渠道，全满才排队 —— "
                                                    "上游按 key 限并发时（免费额度多数如此）填它防 429。"
                                                </span>
                                            </div>
                                        </div>
                                    }.into_any()
                                }}

                                // ———————— 请求头 ————————
                                {move || if tab.get() != TAB_HEADERS {
                                    ().into_any()
                                } else {
                                    view! {
                                        <p class="muted small">"所有值加密保存，不回显。留空保留已存值，输入替换；清空值不发送，删行移除请求头。同一 Key 的非认证自定义头会同步到它的全部 API 接入；认证头、密钥和地址请在渠道 Key 管理中修改。"</p>
                                        <p class="muted small">
                                            "值支持模板：" <code>"{{uuid}}"</code> "（每次请求换新 UUID）、"
                                            <code>"{{timestamp_ms}}"</code> "（当前毫秒）、"
                                            <code>"{{session_id}}"</code>
                                            "（同一段对话里保持不变 —— 上游靠它认出\"这还是同一段对话\"，"
                                            "能少算一遍；探活和拉清单没有对话，这个头那时不会发出去）。"
                                        </p>
                                        <div class="table-wrap">
                                        <table class="grid tight">
                                            <tbody>
                                                {move || {
                                                    form_ver.get(); // 只在加/删行时重绘
                                                    let v = f_headers.get_untracked();
                                                    if v.is_empty() {
                                                        return view! {
                                                            <tr>
                                                                <td class="muted">"没有自定义请求头"</td>
                                                            </tr>
                                                        }.into_any();
                                                    }
                                                    v.iter()
                                                        .enumerate()
                                                        .map(|(i, h)| {
                                                            let h = h.clone();
                                                            let name0 = h.name.clone();
                                                            let val0 = if h.action.as_deref() == Some("keep") { String::new() } else { h.value.clone() };
                                                            view! {
                                                                <tr>
                                                                    <td>
                                                                        <input type="text" prop:value=name0
                                                                            placeholder="头名，如 x-opencode-session"
                                                                            on:input=move |ev| {
                                                                                let s = event_target_value(&ev);
                                                                                f_headers
                                                                                    .update(|v| {
                                                                                        if let Some(x) = v.get_mut(i) {
                                                                                            x.name = s;
                                                                                        }
                                                                                    });
                                                                            } />
                                                                    </td>
                                                                    <td>
                                                                        <input type="password" prop:value=val0
                                                                            autocomplete="new-password"
                                                                            aria-label="请求头值"
                                                                            placeholder="已存值留空保留；输入替换"
                                                                            on:input=move |ev| {
                                                                                let s = event_target_value(&ev);
                                                                                f_headers
                                                                                    .update(|v| {
                                                                                        if let Some(x) = v.get_mut(i) {
                                                                                            x.action = Some(if s.is_empty() && x.original_name.is_some() { "keep" } else { "replace" }.into());
                                                                                            x.value = s;
                                                                                        }
                                                                                    });
                                                                            } />
                                                                    </td>
                                                                    <td>
                                                                        <button type="button" class="ghost" on:click=move |_| {
                                                                            f_headers.update(|v| { if let Some(x)=v.get_mut(i) { x.value.clear(); x.action=Some("clear".into()); } });
                                                                            form_ver.update(|v| *v += 1);
                                                                        }>"清空值"</button>
                                                                        <button type="button" class="ghost danger" on:click=move |_| {
                                                                            f_headers.update(|v| { v.remove(i); });
                                                                            form_ver.update(|v| *v += 1);
                                                                        }>"删"</button>
                                                                    </td>
                                                                </tr>
                                                            }
                                                        })
                                                        .collect_view()
                                                        .into_any()
                                                }}
                                            </tbody>
                                        </table>
                                        </div>
                                        <button type="button" class="ghost" on:click=move |_| {
                                            f_headers.update(|v| v.push(HeaderPair::default()));
                                            form_ver.update(|v| *v += 1);
                                        }>"加一个请求头"</button>
                                    }.into_any()
                                }}

                                // ———————— 模型 ————————
                                {move || if tab.get() != TAB_MODELS {
                                    ().into_any()
                                } else {
                                    view! {
                                        <div class="provider-create"><div class="account-field"><label for="connection-new-alias">"添加对外模型名"</label><input id="connection-new-alias" prop:value=new_alias on:input=move|e|new_alias.set(event_target_value(&e)) placeholder="使用标准模型名，推理档位在参数中配置"/></div><button type="button" on:click=move|ev|{let n=new_alias.get_untracked().trim().to_string();if n.is_empty(){ctx.say("请输入模型名");return;}f_models.update(|rows|{add_mapping(rows,&n);});m_open.set(Some(n));new_alias.set(String::new());mver.update(|v|*v+=1);if channel_id.is_some()&&cat_at.get_untracked()==0&&!pulling.get_untracked(){pull(ev);}}>"加入配置"</button></div><p class="muted small">"加入后请保存。能力仅依据真实目录元数据或明确手工设置，不按模型名猜测；获取目录不会发推理请求。"</p>
                                        <div class="pull-bar">
                                            // 这是「模型」段的主操作，用默认的描边按钮（.ghost 是纯文字，
                                            // 用户实测反馈「看着不像能点的」）
                                            <button type="button"
                                                disabled=move || pulling.get() || channel_id.is_none()
                                                on:click=pull
                                            >
                                                {move || if pulling.get() { "获取中…" } else { "获取上游模型" }}
                                            </button>
                                        </div>
                                        {channel_id.is_none().then(|| view! {
                                            <p class="muted small">
                                                "这条渠道还没保存，拿不到它的密钥去问 —— 先点下面的「保存」，弹窗会停在这一段。"
                                            </p>
                                        })}
                                        {move || {
                                            pull_msg
                                                .get()
                                                .map(|(m, ok)| {
                                                    view! {
                                                        <div class=if ok { "banner ok" } else { "banner bad" }>
                                                            {m}
                                                        </div>
                                                    }
                                                })
                                        }}

                                        <nav class="catalog-kind-tabs">{[("all","全部"),("chat","对话"),("embeddings","嵌入"),("rerank","重排"),("image","图像"),("audio","音频"),("video","视频"),("unknown","待识别")].into_iter().map(|(k,label)|view!{<button class:active=move ||catalog_kind.get()==k on:click=move |_|catalog_kind.set(k.into())>{label}<small>{move ||{let known=known_kinds.get();pulled.get().iter().filter(|m|k=="all"||catalog_model_kind(m,&known)==k).count()}}</small></button>}).collect_view()}</nav>
                                        <div class="pull-head">
                                            <input
                                                type="text"
                                                prop:value=move || pull_filter.get()
                                                placeholder="按关键字过滤，如 deepseek"
                                                on:input=move |ev| pull_filter.set(event_target_value(&ev))
                                            />
                                            <button type="button" class="ghost" on:click=select_shown>"全选当前"</button>
                                            <button type="button" class="ghost" on:click=unselect_shown>"取消当前"</button>
                                            <span class="muted small">
                                                {move || {
                                                    let total = pulled.get().len();
                                                    let shown = filter_catalog(
                                                            &visible_catalog(),
                                                            &pull_filter.get_untracked(),
                                                            SHOW_LIMIT,
                                                        )
                                                        .len();
                                                    // 只数**屏幕上这几种行**里勾了几个 —— 以前数的是这条渠道
                                                    // 所有勾过的名字（含 auto 这类不在清单里的），于是「勾了 2 个」
                                                    // 会显示成「认 3 个」（用户 2026-10-18 报的）。
                                                    let shown_names = filter_catalog(
                                                        &visible_catalog(),
                                                        &pull_filter.get_untracked(),
                                                        SHOW_LIMIT,
                                                    );
                                                    let checked = shown_names
                                                        .iter()
                                                        .filter(|m| is_in_use(&f_models.get(), &m.id))
                                                        .count();
                                                    if total == 0 {
                                                        // 还没有清单：这行没什么可数的（列表自己会说怎么办）
                                                        String::new()
                                                    } else {
                                                        // 清单是什么时候拿的：做成行内的一个括注，
                                                        // 不再单起一段说明文字
                                                        let at = cat_at.get();
                                                        let now = crate::now_ms();
                                                        let when = if at <= 0 {
                                                            String::new()
                                                        } else if at >= now {
                                                            "刚刚".to_string()
                                                        } else {
                                                            fmt::ago(now, at)
                                                        };
                                                        if when.is_empty() {
                                                            format!(
                                                                "上游报 {total} 个 · 列出 {shown} 个 · 勾了 {checked} 个",
                                                            )
                                                        } else {
                                                            format!(
                                                                "上游报 {total} 个（{when}）· 列出 {shown} 个 · 勾了 {checked} 个",
                                                            )
                                                        }
                                                    }
                                                }}
                                            </span>
                                        </div>

                                        <div class="m-list">
                                            {move || {
                                                // 结构性的东西：清单 + 过滤 + mver（勾/取消/加/删之后重排）。
                                                // 打字**不**在这儿重排 —— 输入框在「详情」里，重排会丢焦点。
                                                mver.get();
                                                let catalog = visible_catalog();
                                                let filter = pull_filter.get();
                                                // 这份清单只放**上游报回来的名字**（用户 2026-10-18：
                                                // 上游没有的名字不许混进来 —— 虚拟组名 auto 这类会让人
                                                // 以为上游真有这个模型）。自己认的名字不在这一列显示。
                                                let mut names: Vec<String> = filter_catalog(&catalog,&filter,SHOW_LIMIT).into_iter().map(|m|m.id).collect();
                                                for mapping in f_models.get(){if mapping.model.to_lowercase().contains(&filter.trim().to_lowercase())&&!names.contains(&mapping.model){names.push(mapping.model);}}
                                                if names.is_empty() {
                                                    return view! {
                                                        <p class="muted small">
                                                            "还没有模型名，请先获取上游模型。"
                                                        </p>
                                                    }.into_any();
                                                }
                                                names
                                                    .into_iter()
                                                    .map(|name| {
                                                        let info = catalog.iter().find(|c| c.id == name).cloned();
                                                        let owner = info.as_ref().and_then(|i| i.owned_by.clone());
                                                        let ctx_len = info.as_ref().and_then(|i| i.context_window);
                                                        let price = info
                                                            .as_ref()
                                                            .and_then(|i| i.price_note.clone().map(|p| (p, i.is_free)));
                                                        let vision_claim = info.as_ref().and_then(|i| i.vision);
                                                        // 每条闭包各拿一份克隆，别互相移动
                                                        let n_ck = name.clone();
                                                        let n_add = name.clone();
                                                        let n_del_ck = name.clone();
                                                        let n_open = name.clone();
                                                        let n_close_btn = name.clone();
                                                        let n_close_body = name.clone();
                                                        let n_field = name.clone();
                                                        let n_vis_ck = name.clone();
                                                        let n_vis_ch = name.clone();
                                                        let n_test = name.clone();
                                                        let cur = f_models
                                                            .get_untracked()
                                                            .into_iter()
                                                            .find(|m| m.model.trim() == name.trim());
                                                        let cur_up =
                                                            cur.as_ref().and_then(|m| m.upstream.clone()).unwrap_or_default();
                                                        let open_me = move |_| {
                                                            if m_open.get_untracked().as_deref()
                                                                == Some(n_open.as_str())
                                                            {
                                                                m_open.set(None);
                                                            } else {
                                                                m_open.set(Some(n_open.clone()));
                                                            }
                                                        };
                                                        let is_open_btn = move || {
                                                            m_open.get().as_deref() == Some(n_close_btn.as_str())
                                                        };
                                                        let is_open_body = move || {
                                                            m_open.get().as_deref() == Some(n_close_body.as_str())
                                                        };
                                                        let n_for_reasoning = name.clone();
                                                        let n_on = name.clone();
                                                        view! {
                                                            <div
                                                                class="m-row"
                                                                class:on=move || is_in_use(&f_models.get(), &n_on)
                                                            >
                                                                <div class="m-col">
                                                                    <div class="m-line">
                                                                        <label
                                                                            class="m-pick"
                                                                            title="启用此连接的模型；取消仅停用并保留配置"
                                                                        >
                                                                        <input
                                                                            type="checkbox"
                                                                            prop:checked=move || {
                                                                                is_in_use(&f_models.get(), &n_ck)
                                                                            }
                                                                            on:change=move |ev| {
                                                                                if event_target_checked(&ev) {
                                                                                    f_models
                                                                                        .update(|v| {
                                                                                            add_mapping(v, &n_add);
                                                                                        });
                                                                                    mver.update(|v| *v += 1);
                                                                                    ctx.say("加上了 —— 记得点「保存」");
                                                                                } else {
                                                                                    let had = mapping_has_config(
                                                                                        &f_models.get_untracked(),
                                                                                        &n_del_ck,
                                                                                    );
                                                                                    let go = !had
                                                                                        || web_sys::window()
                                                                                            .and_then(|w| {
                                                                                                w
                                                                                                    .confirm_with_message(
                                                                                                        &format!(
                                                                                                            "「{n_del_ck}」这一条将停用；上游模型、能力与字段配置保留。继续？",
                                                                                                        ),
                                                                                                    )
                                                                                                    .ok()
                                                                                            })
                                                                                            .unwrap_or(false);
                                                                                    if go {
                                                                                        f_models
                                                                                            .update(|v| {
                                                                                                disable_mapping(v, &n_del_ck);
                                                                                            });
                                                                                        if m_open.get_untracked().as_deref()
                                                                                            == Some(n_del_ck.as_str())
                                                                                        {
                                                                                            m_open.set(None);
                                                                                        }
                                                                                        mver.update(|v| *v += 1);
                                                                                        ctx.say("取消了 —— 记得点「保存」");
                                                                                    }
                                                                                }
                                                                            }
                                                                        />
                                                                        </label>
                                                                        <code class="m-name">{name.clone()}</code>
                                                                        <span class="spacer"></span>
                                                                        <button type="button" class="ghost" on:click=open_me>
                                                                            {move || if is_open_btn() { "收起" } else { "详情" }}
                                                                        </button>
                                                                    </div>
                                                                    <div class="m-tags">
                                                                    {owner
                                                                        .map(|o| view! { <span class="tag muted">{o}</span> })}
                                                                    {ctx_len
                                                                        .map(|c| {
                                                                            view! {
                                                                                <span class="tag" title="上游声明的上下文长度，非容量实测">
                                                                                    {format!("上下文 {} · 上游声明", fmt::ctx(c))}
                                                                                </span>
                                                                            }
                                                                        })}
                                                                    {price
                                                                        .map(|(p, free)| {
                                                                            let cls = if free { "tag ok" } else { "tag muted" };
                                                                            view! { <span class=cls title="上游报的价钱">{p}</span> }
                                                                        })}
                                                                    {match vision_claim {
                                                                        Some(true) => {
                                                                            view! {
                                                                                <span class="tag" title="上游声明支持图片输入，自动关联到本渠道对应的上游模型；不是视觉实测结果">
                                                                                    "图片输入 · 上游声明"
                                                                                </span>
                                                                            }
                                                                                .into_any()
                                                                        }
                                                                        Some(false) => {
                                                                            view! {
                                                                                <span class="tag muted" title="上游说这个模型不收图">
                                                                                    "上游说不能收图"
                                                                                </span>
                                                                            }
                                                                                .into_any()
                                                                        }
                                                                        None => ().into_any(),
                                                                    }}

                                                                    </div>
                                                                {move || if !is_open_body() {
                                                                    ().into_any()
                                                                } else {
                                                                    // 这一块每次重画都要重新拿一份克隆：
                                                                    // 里面的 on:input 是 move 闭包，不克隆的话
                                                                    // 这个块就成 FnOnce 了（Leptos 要它能反复跑）。
                                                                    let n_field = n_field.clone();
                                                                    let n_vis_ck = n_vis_ck.clone();
                                                                    let n_vis_ch = n_vis_ch.clone();
                                                                    let n_test = n_test.clone();
                                                                    // 箭头右边那个名字要跟着输入框走 —— 用一个只更新
                                                                    // 这个文本节点的闭包，别让它把整块详情重排（会丢焦点）
                                                                    let map_field = n_field.clone();
                                                                    let feedback_model = n_field.clone();
                                                                    view! {
                                                                        <div class="m-detail">
                                                                            <div class="m-map">
                                                                                "客户端打 " <code>{n_field.clone()}</code>
                                                                                " → 发给上游 "
                                                                                <code>
                                                                                    {move || {
                                                                                        let up = f_models
                                                                                            .get()
                                                                                            .into_iter()
                                                                                            .find(|x| x.model.trim() == map_field.trim())
                                                                                            .and_then(|x| x.upstream)
                                                                                            .unwrap_or_default();
                                                                                        if up.trim().is_empty() { map_field.clone() } else { up }
                                                                                    }}
                                                                                </code>
                                                                            </div>
                                                                            <ContextCapacity channel=match form.get_untracked() { Form::Edit(id)=>Some(id), _=>None } model=n_field.clone() upstream=cur_up.clone() ctx=ctx />
                                                                            <div class="m-f">
                                                                                <span>"能看图"</span>
                                                                                <label class="pick" title="这个模型收不收得下图片（带图的请求只发给勾了的渠道）">
                                                                                    <input type="checkbox"
                                                                                        prop:checked=move || {
                                                                                            f_models
                                                                                                .get()
                                                                                                .iter()
                                                                                                .find(|x| x.model.trim() == n_vis_ck.trim())
                                                                                                .map(|x| x.vision)
                                                                                                .unwrap_or(false)
                                                                                        }
                                                                                        on:change=move |ev| {
                                                                                            let on = event_target_checked(&ev);
                                                                                            f_models
                                                                                                .update(|v| {
                                                                                                    if let Some(x) = v
                                                                                                        .iter_mut()
                                                                                                        .find(|x| x.model.trim() == n_vis_ch.trim())
                                                                                                    {
                                                                                                        x.vision = on;
                                                                                                    }
                                                                                                });
                                                                                        } />
                                                                                    "能收图"
                                                                                </label>
                                                                                <button type="button"
                                                                                    class="ghost"
                                                                                    disabled=move || vt_busy.get().is_some()
                                                                                    on:click=move |_| {
                                                                                        match channel_id {
                                                                                            Some(id) => {
                                                                                                let up = f_models
                                                                                                    .get_untracked()
                                                                                                    .into_iter()
                                                                                                    .find(|x| x.model.trim() == n_test.trim())
                                                                                                    .and_then(|x| x.upstream)
                                                                                                    .unwrap_or_default();
                                                                                                vision_test((id, n_test.clone(), up))
                                                                                            }
                                                                                            None => {
                                                                                                ctx
                                                                                                    .say(
                                                                                                        "还没保存：先点「保存」，再测它认不认得图",
                                                                                                    )
                                                                                            }
                                                                                        }
                                                                                    }
                                                                                >
                                                                                    "测一下能不能看图"
                                                                                </button>
                                                                            </div>
                                                                            <super::model_reasoning::ReasoningConfig ctx=ctx channel=channel_id model=n_for_reasoning.clone()/>
                                                                            <p class="muted small">
                                                                                "「能看图」可来自上游图片输入声明、人工设置或视觉实测；点上面按钮可真发图验证，"
                                                                                "答对后会自动勾上。带图的请求只会发给勾了的渠道 —— 一条都没勾就回 422 说清楚，"
                                                                                "而不是把图悄悄丢掉。"
                                                                            </p>
                                                                            {move || {
                                                                                match vt_msg.get() {
                                                                                    Some((id, tested, text, ok)) if Some(id) == channel_id && tested == feedback_model => {
                                                                                        view! {
                                                                                            <div class=if ok { "banner ok" } else { "banner bad" }>
                                                                                                {text}
                                                                                            </div>
                                                                                        }
                                                                                            .into_any()
                                                                                    }
                                                                                    _ => ().into_any(),
                                                                                }
                                                                            }}

                                                                        </div>
                                                                    }.into_any()
                                                                }}
                                                                </div>
                                                            </div>
                                                        }
                                                    })
                                                    .collect_view()
                                                    .into_any()
                                            }}
                                        </div>



                                    }.into_any()
                                }}
                            </div>

                            <div class="modal-foot module-dialog-actions">
                                <Show when=move||!mutation_error.get().is_empty()><p class="banner bad" role="alert">{move||mutation_error.get()}</p></Show>
                                {editing
                                    .then(|| {
                                        view! { <button type="button" class="ghost danger" disabled=move||mutating.get() on:click=clear_key>"清空密钥"</button> }
                                    })}
                                <span class="spacer"></span>
                                <button type="button" class="ghost" disabled=move||mutating.get() on:click=move |_| {form.set(Form::Closed);editor_open.set(false);}>
                                    "取消"
                                </button>
                                <button type="button" class="primary" disabled=move||mutating.get() on:click=save>"保存"</button>
                            </div>
                    </div>
                }.into_any()
            }}
            </super::ModuleDialog>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invalid_concurrency_never_degrades_to_unlimited() {
        assert_eq!(parse_cap(" 0 "), Ok(0));
        assert_eq!(parse_cap("17"), Ok(17));
        for value in ["", "-1", "1.5", "4294967296"] {assert!(parse_cap(value).is_err());}
    }

    #[test]
    fn protocol_controls_preserve_flags_and_native_order() {
        let raw=r#"{"native":["messages","responses"],"allow_conversion":true,"native_input_audio":false}"#;
        let added=edit_protocol(raw,ProtocolChange::Native("chat",true));
        assert_eq!(protocol_names(&added),vec!["messages","responses","chat"]);
        assert!(protocol_flag(&added,"allow_conversion"));
        let preferred=edit_protocol(&added,ProtocolChange::Primary("responses"));
        assert_eq!(protocol_names(&preferred),vec!["responses","messages","chat"]);
        let removed=edit_protocol(&preferred,ProtocolChange::Native("messages",false));
        assert_eq!(protocol_names(&removed),vec!["responses","chat"]);
        assert!(crate::admin_api::protocols(&removed).is_ok());
    }
    #[test]
    fn protocol_controls_use_existing_audio_and_empty_protocol_validation() {
        let raw=r#"{"native":["chat"],"allow_conversion":false}"#;
        let audio=edit_protocol(raw,ProtocolChange::Flag("native_input_audio",true));
        assert!(crate::admin_api::protocols(&audio).is_ok());
        let empty=edit_protocol(&audio,ProtocolChange::Native("chat",false));
        assert!(crate::admin_api::protocols(&empty).is_err());
        assert_eq!(edit_protocol("broken",ProtocolChange::Flag("allow_conversion",true)),"broken");
    }

    fn up(id: &str) -> UpstreamModel {
        UpstreamModel {
            id: id.to_string(),
            ..Default::default()
        }
    }

    fn mapping(model: &str, upstream: Option<&str>) -> ModelPair {
        ModelPair {
            model: model.to_string(),
            enabled: true,
            reasoning: None,
            upstream: upstream.map(str::to_string),
            vision: false,
            drop_fields: String::new(),
        }
    }

    #[test]
    fn disable_and_reenable_preserve_mapping_configuration() {
        let mut rows = vec![mapping("m", Some("upstream"))];
        rows[0].vision = true;
        rows[0].drop_fields = "field".into();
        assert_eq!(disable_mapping(&mut rows, "m"), 1);
        assert!(!is_in_use(&rows, "m"));
        let saved = mappings_to_save(&rows).0;
        assert_eq!(saved.len(), 1);
        assert!(!saved[0].enabled);
        assert!(saved[0].vision);
        assert_eq!(saved[0].upstream.as_deref(), Some("upstream"));
        assert_eq!(saved[0].drop_fields, "field");
        assert!(add_mapping(&mut rows, "m"));
        assert_eq!(rows.len(), 1);
        assert!(rows[0].enabled);
        assert!(rows[0].vision);
    }
    #[test]
    fn filter_is_case_insensitive_and_limited() {
        let all = vec![up("deepseek-v4.1-flash"), up("BGE-M3"), up("gpt-oss")];
        let ids = |v: Vec<UpstreamModel>| v.into_iter().map(|m| m.id).collect::<Vec<_>>();
        assert_eq!(filter_catalog(&all, "", 10).len(), 3, "不过滤就全列");
        assert_eq!(
            ids(filter_catalog(&all, "deep", 10)),
            vec!["deepseek-v4.1-flash"]
        );
        assert_eq!(
            ids(filter_catalog(&all, "BGE", 10)),
            vec!["BGE-M3"],
            "过滤不分大小写"
        );
        assert_eq!(
            ids(filter_catalog(&all, "  gpt  ", 10)),
            vec!["gpt-oss"],
            "两头空白忽略"
        );
        assert_eq!(
            filter_catalog(&all, "", 2).len(),
            2,
            "显示有上限，免得塞爆 DOM"
        );
        assert!(filter_catalog(&all, "没有这个名字", 10).is_empty());
    }

    /// 勾选状态就是模型表本身：加一条就"认这个名字"，删一条就不再认。
    #[test]
    fn ticking_a_name_is_the_mapping_itself() {
        let mut rows: Vec<ModelPair> = Vec::new();
        assert!(!is_in_use(&rows, "deepseek-flash"));

        assert!(add_mapping(&mut rows, "deepseek-flash"));
        assert!(is_in_use(&rows, "deepseek-flash"), "加进来就该是认它");
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].upstream, None, "没填上游名字 = 同名发出去");
        assert!(!rows[0].vision, "刚加的名字不许猜能力");
        assert!(rows[0].drop_fields.is_empty(), "刚加的名字一个字段都不丢");

        // 连点两次不该堆重复行
        assert!(!add_mapping(&mut rows, "deepseek-flash"));
        assert_eq!(rows.len(), 1);

        // 空名字进不来；两头的空白不算名字的一部分
        assert!(!add_mapping(&mut rows, "   "));
        assert!(add_mapping(&mut rows, "  bge-m3  "));
        assert!(is_in_use(&rows, "bge-m3"));
        assert_eq!(rows.len(), 2);
    }

    /// 取消勾选 = 把那一条删掉；删之前要能问出"这一条配过东西吗"，
    /// 不然用户不知道自己的「能看图」/「要丢的字段」跟着没了。
    #[test]
    fn unticking_removes_it_and_reports_what_would_be_lost() {
        let mut rows = vec![
            mapping("auto", Some("v4.1flash")),
            mapping("v4.1flash", None),
        ];
        rows[1].vision = true;

        assert!(!mapping_has_config(&rows, "auto"), "这条路没配过东西");
        assert!(
            mapping_has_config(&rows, "v4.1flash"),
            "标过能看图，取消前要问一句"
        );
        assert!(!mapping_has_config(&rows, "没有的名字"));

        assert_eq!(drop_mapping(&mut rows, "v4.1flash"), 1);
        assert_eq!(rows.len(), 1, "只删同名的那一条，别名那条不动");
        assert_eq!(rows[0].model, "auto");
        assert_eq!(
            drop_mapping(&mut rows, "v4.1flash"),
            0,
            "再删一次什么也不删"
        );
        // 别名那条也在用它，但键是客户端名字
        assert!(!is_in_use(&rows, "v4.1flash"));
        assert!(is_in_use(&rows, "auto"));
    }

    #[test]
    fn bulk_ticking_never_double_adds() {
        let mut rows: Vec<ModelPair> = Vec::new();
        let list: Vec<String> = ["a", "b", "a", "  ", "c"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(add_many(&mut rows, &list), 3, "重复的和空名字不算");
        assert_eq!(add_many(&mut rows, &list), 0);
        assert_eq!(rows.len(), 3);
    }

    /// 保存前把重复的客户端名字拦下来：一个名字只能一条映射，
    /// 不拦的话后写的那条会把前一条盖掉，用户改过的「能看图」就悄悄没了。
    #[test]
    fn duplicate_client_names_are_caught_before_saving() {
        let rows = vec![
            mapping("auto", Some("v4.1flash")),
            mapping("bge-m3", None),
            mapping(" auto ", Some("x")),
            mapping("", None),
            mapping("", Some("y")),
        ];
        assert_eq!(duplicate_client_names(&rows), vec!["auto".to_string()]);
    }

    #[test]
    fn saving_trims_and_drops_blank_rows_honestly() {
        let rows = vec![
            ModelPair {
                model: "  auto  ".into(),
                enabled: true,
                reasoning: None,
                upstream: Some("   ".into()),
                vision: true,
                drop_fields: "reasoning_effort".into(),
            },
            mapping("bge-m3", Some(" BAAI/bge-m3 ")),
            mapping("   ", None),
        ];
        let (out, skipped) = mappings_to_save(&rows);
        assert_eq!(skipped, 1, "空名字的行要如实回报丢了几条");
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].model, "auto");
        assert_eq!(out[0].upstream, None, "上游那栏全是空白 = 同名发出去");
        assert!(out[0].vision, "已经实测标上的能力不许被抹掉");
        assert_eq!(out[0].drop_fields, "reasoning_effort");
        assert_eq!(out[1].model, "bge-m3");
        assert_eq!(
            out[1].upstream.as_deref(),
            Some("BAAI/bge-m3"),
            "两头空白去掉"
        );
    }
}

// ─────────── 渠道页加模型 = 顺手建组（2026-10-18，按用户要求改） ───────────

#[component]
fn ContextCapacity(
    channel: Option<i64>,
    model: String,
    upstream: String,
    ctx: Ctx,
) -> impl IntoView {
    let upstream = if upstream.trim().is_empty() {
        model.clone()
    } else {
        upstream
    };
    let model = StoredValue::new(model);
    let upstream = StoredValue::new(upstream);
    let data = RwSignal::new(serde_json::Value::Null);
    let capacity = RwSignal::new(String::new());
    let message = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let load = move || {
        let Some(id) = channel else {
            message.set("请先保存模型映射，再设置上下文".into());
            return;
        };
        busy.set(true);
        leptos::task::spawn_local(async move {
            match api::context_capacity(id, &model.get_value(), &upstream.get_value()).await {
                Ok(v) => {
                    capacity.set(
                        v["override_tokens"]
                            .as_i64()
                            .map(|n| n.to_string())
                            .unwrap_or_default(),
                    );
                    data.set(v);
                    message.set(String::new());
                }
                Err(e) => {
                    ctx.note_err(&e);
                    message.set(e.message);
                }
            }
            busy.set(false);
        });
    };
    load();
    let save_capacity = move |clear: bool| {
        let Some(id) = channel else {
            return;
        };
        let tokens = if clear {
            None
        } else {
            match capacity.get_untracked().parse::<i64>() {
                Ok(n) if n > 0 => Some(n),
                _ => {
                    message.set("请输入正整数 tokens".into());
                    return;
                }
            }
        };
        busy.set(true);
        leptos::task::spawn_local(async move {
            match api::set_context_override(id, &model.get_value(), &upstream.get_value(), tokens)
                .await
            {
                Ok(()) => load(),
                Err(e) => {
                    ctx.note_err(&e);
                    message.set(e.message);
                    busy.set(false);
                }
            }
        });
    };
    view! {
        <div class="m-f">
            <span>"上下文长度（tokens）"</span>
            <p>{move || data.get()["override_tokens"].as_i64().map(|n|format!("当前用户确认：{n} tokens（优先）")).unwrap_or_else(||"尚无用户确认容量".into())}</p>
            <div class="row">
                <input type="number" min="1" step="1" placeholder="正整数 tokens" prop:value=move ||capacity.get() on:input=move |ev|capacity.set(event_target_value(&ev)) />
                <button type="button" disabled=move ||busy.get() on:click=move |_|save_capacity(false)>"保存"</button>
                <button type="button" disabled=move ||busy.get() || data.get()["override_tokens"].is_null() on:click=move |_|save_capacity(true)>"清除"</button>
            </div>
            <p class="bad-text">{move ||message.get()}</p>
        </div>
    }
}
