//! User-facing configuration metadata; never infer limits from a model name.
use leptos::prelude::*;
use serde_json::Value;
use wasm_bindgen::JsCast;

fn tokens(value: &Value) -> String {
    value.as_i64().filter(|v| *v > 0).map(|v| format!("{v} Token")).unwrap_or_else(|| "未知".into())
}

fn source_label(source: Option<&str>) -> &'static str {
    match source.unwrap_or("unknown") {
        "official_documentation" => "官方文档标称",
        "model_specification" => "模型规格记录",
        "source_declared" | "upstream" => "来源声明",
        "manual" => "人工设置",
        "multiple_sources" => "多来源保守汇总",
        "dynamic" => "动态路由，参数随实际模型变化",
        _ => "暂无可确认参数",
    }
}

pub(crate) fn parameter_lines(p: &Value) -> Vec<(String, String)> {
    let mut lines = vec![("上下文窗口".into(), tokens(&p["context_window"]))];
    lines.push(("参数依据".into(), source_label(p["evidence"]["source"].as_str()).into()));
    if let Some(source) = p["context_evidence"]["source"].as_str() {
        lines.push(("上下文依据".into(), source_label(Some(source)).into()));
    }
    for (key, label) in [("thinking_on", "开启思考"), ("thinking_off", "关闭思考")] {
        lines.push((format!("{label} · 最大输入"), tokens(&p["max_input_tokens"][key])));
        for field in ["max_tokens", "max_completion_tokens"] {
            let limit = &p["output_limits"][field];
            let scope = match limit["semantics"].as_str() {
                Some("answer_only") => "仅回答",
                Some("total_output") => "思考与回答总量",
                _ => "计数范围未知",
            };
            lines.push((format!("{label} · {field}"), format!("{}（{scope}）", tokens(&limit[key]))));
        }
    }
    let levels = p["reasoning"]["levels"].as_array().map(|v|v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" / ")).filter(|v|!v.is_empty()).unwrap_or_else(||"未知".into());
    let level_label = p["reasoning"]["effort_wire"].as_str().filter(|v|!v.is_empty()).map(|field|format!("推理档位（{field}）")).unwrap_or_else(||"推理档位".into());
    lines.push((level_label, levels));
    if let Some(default) = p["reasoning"]["default_effort"].as_str() {
        lines.push(("当前默认推理档位".into(), default.into()));
    }
    lines
}

fn desktop_hover() -> bool {
    web_sys::window().and_then(|w|w.match_media("(hover: hover) and (pointer: fine) and (min-width: 641px)").ok().flatten()).is_some_and(|m|m.matches())
}

#[component]
pub(crate) fn ModelParameters(name: String, parameters: Value, #[prop(default=false)] compact: bool) -> impl IntoView {
    let open = RwSignal::new(false);
    let pinned = RwSignal::new(false);
    let focused = RwSignal::new(false);
    let hover_dismissed = RwSignal::new(false);
    let escape = leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |e| {
        if e.key()=="Escape" && open.get_untracked() { pinned.set(false); hover_dismissed.set(true); open.set(false); }
    });
    on_cleanup(move ||escape.remove());
    let title = format!("{name} 的模型参数");
    // Logical names may contain spaces/punctuation; an encoded ID keeps the
    // controls relationship unique without exposing any internal source ID.
    let panel_id = format!("model-parameters-{}", name.as_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>());
    let lines = parameter_lines(&parameters);
    let constraints = parameters["constraints"].as_array().map(|a|a.iter().filter_map(Value::as_str).map(str::to_owned).collect::<Vec<_>>()).unwrap_or_default();
    view! {
        <div class=if compact {"model-parameter-entry model-parameter-inline"}else{"model-parameter-entry"} on:mouseleave=move |_| { if !pinned.get_untracked() && !focused.get_untracked() { open.set(false); } }
            on:focusin=move |_| { focused.set(true); hover_dismissed.set(false); if desktop_hover() { open.set(true); } }
            on:focusout=move |e| {
                let inside = e.current_target().and_then(|root|root.dyn_into::<web_sys::Node>().ok()).is_some_and(|root|
                    e.related_target().and_then(|next|next.dyn_into::<web_sys::Node>().ok()).is_some_and(|next|root.contains(Some(&next))));
                focused.set(inside);
                if !inside && !pinned.get_untracked() { open.set(false); }
            }>
            <div class="model-parameter-heading">{(!compact).then(||view!{<code>{name}</code>})}
                <button type="button" class="model-parameter-trigger ghost" aria-label=title.clone() aria-controls=panel_id.clone()
                    aria-expanded=move ||open.get().to_string()
                    on:mouseenter=move |_| { if desktop_hover() && !hover_dismissed.get_untracked() { open.set(true); } }
                    on:mousemove=move |e| {
                        // Layout/scroll anchoring can synthesize enter events on
                        // dismissal; only an actual pointer move can reopen it.
                        if desktop_hover() && (e.movement_x()!=0 || e.movement_y()!=0) { hover_dismissed.set(false); open.set(true); }
                    }
                    on:click=move |_| { let next=!pinned.get_untracked(); pinned.set(next); hover_dismissed.set(!next); open.set(next); }>
                    <span aria-hidden="true">"ⓘ"</span><span>"参数"</span>
                </button>
            </div>
            <div class="model-parameter-panel" id=panel_id role="region" aria-label=title tabindex="0" hidden=move ||!open.get()>
                <p class="model-parameter-note">"用于客户端手工配置，单位为 Token。标称与声明值未经容量压测；输入和输出共同占用上下文；思考模式仅在模型支持时适用。"</p>
                <dl>{lines.into_iter().map(|(label,value)|view!{<div><dt>{label}</dt><dd>{value}</dd></div>}).collect_view()}</dl>
                {constraints.into_iter().map(|text|view!{<p class="model-parameter-note">{text}</p>}).collect_view()}
                <p class="model-parameter-note">"API：GET /v1/models → model_parameters。客户端若忽略扩展字段，可按此处填写；未知项请向管理员确认。"</p>
                <p class="model-parameter-note">"点击参数可固定或关闭；按 Esc 关闭。"</p>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn manual_configuration_distinguishes_modes_and_answer_only_caps() {
        let lines=parameter_lines(&json!({"context_window":1000000,"max_input_tokens":{"thinking_on":983616,"thinking_off":991808},"output_limits":{"max_tokens":{"thinking_on":131072,"thinking_off":131072,"semantics":"answer_only"},"max_completion_tokens":{"thinking_on":131072,"thinking_off":131072,"semantics":"total_output"}},"reasoning":{"levels":["none","high"],"effort_wire":"reasoning_effort"},"evidence":{"source":"official_documentation"}}));
        assert!(lines.contains(&("上下文窗口".into(),"1000000 Token".into())));
        assert!(lines.contains(&("参数依据".into(),"官方文档标称".into())));
        assert!(lines.contains(&("开启思考 · max_tokens".into(),"131072 Token（仅回答）".into())));
        assert!(lines.contains(&("关闭思考 · 最大输入".into(),"991808 Token".into())));
        assert!(lines.contains(&("推理档位（reasoning_effort）".into(),"none / high".into())));
    }
    #[test]
    fn reasoning_label_uses_the_actual_native_parameter_path() {
        let lines=parameter_lines(&json!({"reasoning":{"levels":["high"],"effort_wire":"output_config.effort"}}));
        assert!(lines.contains(&("推理档位（output_config.effort）".into(),"high".into())));
        assert!(!format!("{lines:?}").contains("reasoning_effort"));
    }
    #[test]
    fn absent_or_invalid_metadata_is_not_inferred_from_model_name_or_usage_references() {
        let lines=parameter_lines(&json!({"context_window":-1,"output_usage_reference":12345}));
        assert_eq!(lines[0].1,"未知");
        assert!(lines.iter().filter(|(label,_)|label.contains("max_tokens")).all(|(_,value)|value.starts_with("未知")));
        assert!(!format!("{lines:?}").contains("12345"));
    }
}
