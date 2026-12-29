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

fn positive(value: &Value) -> Option<i64> {
    value.as_i64().filter(|v| *v > 0)
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "chat" => "对话生成", "embeddings" => "向量", "rerank" => "重排", "tools" => "工具",
        "audio" => "音频", "asr" => "语音识别", "tts" => "语音合成", "image" => "图像", "video" => "视频",
        _ => "尚未声明",
    }
}

fn output_scope(value: &Value) -> &'static str {
    match value.as_str() {
        Some("answer_only") => "仅回答",
        Some("total_output") => "思考与回答总量",
        _ => "计数范围未声明",
    }
}

fn metric_line(name: &str, metric: &Value) -> Option<(String, String)> {
    let label = match name {
        "embedding_dimensions" => "向量输出维度",
        "max_documents" | "max_documents_per_request" => "单次最大文档数",
        "max_batch_size" => "最大批量数",
        "max_top_n" | "rerank_top_n" => "最大重排结果数",
        "max_input_characters" => "最大输入字符数",
        "max_audio_seconds" | "max_audio_duration_seconds" | "max_audio_duration" => "最大音频时长",
        "audio_duration_seconds" => "音频时长",
        "sample_rate" | "sample_rate_hz" | "audio_sample_rate" => "音频采样率",
        "image_width" | "max_image_width" => "图像宽度",
        "image_height" | "max_image_height" => "图像高度",
        "max_image_pixels" => "最大图像像素数",
        "max_images" => "最大图像数",
        "max_video_seconds" | "max_video_duration_seconds" => "最大视频时长",
        "max_frames" => "最大帧数",
        "frame_rate" | "frames_per_second" | "max_frame_rate" => "视频帧率",
        "runtime_context_window" => "运行时上下文声明",
        "training_context_window" => "训练上下文声明",
        _ => return None,
    };
    let value = positive(&metric["value"])?;
    let unit = match metric["unit"].as_str()? {
        "token" => "Token", "dimension" => "维", "document" => "份文档", "second" => "秒",
        "millisecond" => "毫秒", "character" => "字符", "byte" => "字节", "image" => "张",
        "video" => "段", "pixel" => "像素", "frame" => "帧", "frame_per_second" => "帧/秒", "count" => "个",
        _ => return None,
    };
    Some((label.into(), format!("{value} {unit}")))
}

fn single_parameter_lines(p: &Value) -> Vec<(String, String)> {
    let mut lines = vec![("上下文窗口".into(), tokens(&p["context_window"]))];
    if positive(&p["context_limits"]["manual"]).is_some() && positive(&p["context_limits"]["source_declared"]).is_some()
        && p["context_limits"]["manual"] != p["context_limits"]["source_declared"] {
        lines.push(("人工上下文设置".into(),tokens(&p["context_limits"]["manual"])));
        lines.push(("来源上下文声明".into(),tokens(&p["context_limits"]["source_declared"])));
    }
    let kind = p["kind"].as_str().unwrap_or("unknown");
    let generation = !matches!(kind, "embeddings" | "rerank" | "tools" | "audio" | "asr" | "tts" | "image" | "video");
    if kind != "unknown" && !kind.is_empty() {
        lines.push(("模型用途".into(), kind_label(kind).into()));
    }
    lines.push(("参数依据".into(), source_label(p["evidence"]["source"].as_str()).into()));
    if let Some(source) = p["context_evidence"]["source"].as_str() {
        lines.push(("上下文依据".into(), source_label(Some(source)).into()));
    }
    let mut protocols = p["protocols"].as_array().into_iter().flatten().filter_map(Value::as_str).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    if protocols.is_empty() {
        if let Some(protocol) = p["protocol"].as_str().filter(|s| !s.is_empty()) { protocols.push(protocol); }
    }
    if generation && !protocols.is_empty() {
        let labels = protocols.into_iter().map(|protocol| match protocol { "chat" => "Chat Completions", "responses" => "Responses", "messages" => "Messages", other => other }).collect::<Vec<_>>();
        lines.push(("来源协议".into(), labels.join(" / ")));
    }
    let mode_output = generation && ["max_tokens", "max_completion_tokens"].iter().any(|field|
        ["thinking_on", "thinking_off"].iter().any(|mode| positive(&p["output_limits"][*field][*mode]).is_some()));
    let mut has_input = false;
    let mut has_native_output = false;
    if mode_output {
        for (key, label) in [("thinking_on", "开启思考"), ("thinking_off", "关闭思考")] {
            if positive(&p["max_input_tokens"][key]).is_some() {
                lines.push((format!("{label} · 最大输入"), tokens(&p["max_input_tokens"][key])));
                has_input = true;
            }
            for field in ["max_tokens", "max_completion_tokens"] {
                let limit = &p["output_limits"][field];
                if positive(&limit[key]).is_some() {
                    lines.push((format!("{label} · {field}"), format!("{}（{}）", tokens(&limit[key]), output_scope(&limit["semantics"]))));
                    has_native_output = true;
                }
            }
        }
    } else {
        let direct = positive(&p["max_input_tokens"]);
        let on = positive(&p["max_input_tokens"]["thinking_on"]);
        let off = positive(&p["max_input_tokens"]["thinking_off"]);
        if let Some(value) = direct.or(on.filter(|_| on == off)) {
            lines.push(("最大输入".into(), format!("{value} Token")));
            has_input = true;
        } else if generation {
            for (value,label) in [(on,"开启思考 · 最大输入"),(off,"关闭思考 · 最大输入")] {
                if let Some(value) = value { lines.push((label.into(),format!("{value} Token"))); has_input=true; }
            }
        }
    }
    if generation && !mode_output {
        for output in p["output_parameters"].as_array().into_iter().flatten() {
            let Some(field) = output["field"].as_str().filter(|s| matches!(*s, "max_tokens" | "max_completion_tokens" | "max_output_tokens")) else { continue; };
            if positive(&output["max_tokens"]).is_none() { continue; }
            let value = format!("{}（{}；{}）", tokens(&output["max_tokens"]), output_scope(&output["semantics"]), source_label(output["source"].as_str()));
            let row = (format!("原生输出参数 · {field}"), value);
            if !lines.contains(&row) { lines.push(row); }
            has_native_output = true;
        }
    }
    if positive(&p["source_limits"]["max_input_tokens"]).is_some() {
        lines.push(("目录输入/上下文声明".into(), tokens(&p["source_limits"]["max_input_tokens"])));
    }
    if generation && positive(&p["source_limits"]["max_output_tokens"]).is_some() {
        lines.push(("目录输出声明（非原生参数上限）".into(), tokens(&p["source_limits"]["max_output_tokens"])));
    }
    if positive(&p["admission_bounds"]["max_input_tokens"]).is_some() {
        lines.push(("本地输入准入边界".into(), tokens(&p["admission_bounds"]["max_input_tokens"])));
    }
    if generation && positive(&p["admission_bounds"]["max_output_tokens"]).is_some() {
        lines.push(("本地输出预留边界（非上游参数）".into(), tokens(&p["admission_bounds"]["max_output_tokens"])));
    }
    for (key, label) in [("input_tokens", "输入用量参考（非上限）"), ("output_tokens", "输出用量参考（非上限）")] {
        if let Some(value) = p["usage_references"][key].as_i64().filter(|v| *v >= 0) {
            lines.push((label.into(), format!("{value} Token")));
        }
    }
    if let Some(metrics) = p["metrics"].as_object() {
        for (name, metric) in metrics {
            if let Some(row) = metric_line(name, metric) { lines.push(row); }
        }
    }
    let mut has_levels = false;
    if generation {
        let levels = p["reasoning"]["levels"].as_array().map(|v|v.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" / ")).filter(|v|!v.is_empty());
        if let Some(levels) = levels {
            let label = p["reasoning"]["effort_wire"].as_str().filter(|v|!v.is_empty()).map(|field|format!("推理档位（{field}）")).unwrap_or_else(||"推理档位".into());
            lines.push((label, levels));
            has_levels = true;
        }
        if let Some(default) = p["reasoning"]["default_effort"].as_str() {
            lines.push(("当前默认推理档位".into(), default.into()));
        }
    }
    let mut missing = Vec::new();
    if !has_input { missing.push("输入上限"); }
    if generation && !has_native_output { missing.push("原生输出参数上限"); }
    if generation && !has_levels { missing.push("推理档位"); }
    if !missing.is_empty() {
        lines.push(("尚未声明".into(), missing.join("、")));
    }
    lines
}

pub(crate) fn parameter_lines(p: &Value) -> Vec<(String, String)> {
    let mut lines = single_parameter_lines(p);
    let mut variants = Vec::new();
    for variant in p["source_variants"].as_array().into_iter().flatten().filter(|v| v.is_object()) {
        if !variants.contains(&variant) { variants.push(variant); }
    }
    if variants.len() > 1 {
        lines.push(("来源差异".into(), "按匿名来源分别列出；缺失声明仍为未知，不能用其他来源补齐。".into()));
        for (index, variant) in variants.into_iter().enumerate() {
            for (label, value) in single_parameter_lines(variant) {
                lines.push((format!("来源 {} · {label}", index + 1), value));
            }
            for constraint in variant["constraints"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                lines.push((format!("来源 {} · 限制", index + 1), constraint.into()));
            }
        }
    }
    lines
}

pub(crate) fn compact_parameter_lines(p: &Value) -> Vec<(String, String)> {
    let context = tokens(&p["context_window"]);

    let max_input = if let Some(v) = positive(&p["max_input_tokens"]) {
        format!("{v} Token")
    } else {
        let on = positive(&p["max_input_tokens"]["thinking_on"]);
        let off = positive(&p["max_input_tokens"]["thinking_off"]);
        match (on, off) {
            (Some(a), Some(b)) if a == b => format!("{a} Token"),
            (Some(a), Some(b)) => format!("{a} / {b} Token"),
            (Some(a), None) | (None, Some(a)) => format!("{a} Token"),
            (None, None) => positive(&p["source_limits"]["max_input_tokens"])
                .or_else(|| positive(&p["admission_bounds"]["max_input_tokens"]))
                .map(|v| format!("{v} Token"))
                .unwrap_or_else(|| "未知".into()),
        }
    };

    let mut outputs = Vec::new();
    for output in p["output_parameters"].as_array().into_iter().flatten() {
        if let Some(v) = positive(&output["max_tokens"]) {
            if !outputs.contains(&v) { outputs.push(v); }
        }
    }
    if outputs.is_empty() {
        for field in ["max_output_tokens", "max_completion_tokens", "max_tokens"] {
            for mode in ["thinking_on", "thinking_off"] {
                if let Some(v) = positive(&p["output_limits"][field][mode]) {
                    if !outputs.contains(&v) { outputs.push(v); }
                }
            }
        }
    }
    if outputs.is_empty() {
        if let Some(v) = positive(&p["source_limits"]["max_output_tokens"])
            .or_else(|| positive(&p["admission_bounds"]["max_output_tokens"]))
        {
            outputs.push(v);
        }
    }
    let max_output = if outputs.is_empty() {
        "未知".into()
    } else {
        format!(
            "{} Token",
            outputs.into_iter().map(|v| v.to_string()).collect::<Vec<_>>().join(" / ")
        )
    };

    let reasoning = p["reasoning"]["levels"]
        .as_array()
        .map(|v| v.iter().filter_map(Value::as_str).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" / "))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "未知".into());

    let mut protocols = p["protocols"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>();
    if protocols.is_empty() {
        if let Some(protocol) = p["protocol"].as_str().filter(|s| !s.is_empty()) {
            protocols.push(protocol);
        }
    }
    let mut proto_labels = Vec::new();
    for protocol in protocols {
        let label = match protocol {
            "chat" => "Chat Completions",
            "responses" => "Responses",
            "messages" => "Messages",
            other => other,
        };
        if !proto_labels.contains(&label) {
            proto_labels.push(label);
        }
    }
    let protocol_text = if proto_labels.is_empty() {
        "未知".into()
    } else {
        proto_labels.join(" / ")
    };

    vec![
        ("上下文窗口".into(), context),
        ("最大输入".into(), max_input),
        ("最大输出".into(), max_output),
        ("推理档位".into(), reasoning),
        ("调用协议".into(), protocol_text),
    ]
}

fn desktop_hover() -> bool {
    web_sys::window().and_then(|w|w.match_media("(hover: hover) and (pointer: fine) and (min-width: 641px)").ok().flatten()).is_some_and(|m|m.matches())
}

#[component]
pub(crate) fn ModelParameters(name: String, parameters: Value, #[prop(default=false)] compact: bool) -> impl IntoView {
    let open = RwSignal::new(false);
    let pinned = RwSignal::new(false);
    let hover_dismissed = RwSignal::new(false);
    let root_ref = NodeRef::<leptos::html::Div>::new();
    let escape = leptos::leptos_dom::helpers::window_event_listener(leptos::ev::keydown, move |e| {
        if e.key()=="Escape" && open.get_untracked() { pinned.set(false); hover_dismissed.set(true); open.set(false); }
    });
    let outside = leptos::leptos_dom::helpers::window_event_listener(leptos::ev::mousedown, move |e| {
        if !open.get_untracked() { return; }
        let inside = root_ref.get_untracked().is_some_and(|root| {
            let root_node: &web_sys::Node = root.as_ref();
            e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()).is_some_and(|t| root_node.contains(Some(&t)))
        });
        if !inside {
            pinned.set(false);
            hover_dismissed.set(false);
            open.set(false);
        }
    });
    on_cleanup(move || { escape.remove(); outside.remove(); });
    let title = format!("{name} 的模型参数");
    // Logical names may contain spaces/punctuation; an encoded ID keeps the
    // controls relationship unique without exposing any internal source ID.
    let panel_id = format!("model-parameters-{}", name.as_bytes().iter().map(|b|format!("{b:02x}")).collect::<String>());
    let lines = compact_parameter_lines(&parameters);
    view! {
        <div node_ref=root_ref class=if compact {"model-parameter-entry model-parameter-inline"}else{"model-parameter-entry"}
            on:mouseleave=move |_| { if !pinned.get_untracked() { open.set(false); } }
            on:focusout=move |e| {
                let inside = e.current_target().and_then(|root|root.dyn_into::<web_sys::Node>().ok()).is_some_and(|root|
                    e.related_target().and_then(|next|next.dyn_into::<web_sys::Node>().ok()).is_some_and(|next|root.contains(Some(&next))));
                if !inside && !pinned.get_untracked() { open.set(false); }
            }>
            <div class="model-parameter-heading">{(!compact).then(||view!{<code>{name}</code>})}
                <button type="button"
                    class=if compact {"model-parameter-trigger model-parameter-icon-only"}else{"model-parameter-trigger ghost"}
                    class:is-pinned=move || pinned.get()
                    aria-label=title.clone() aria-controls=panel_id.clone()
                    title="悬停查看参数，点击固定显示"
                    aria-expanded=move ||open.get().to_string()
                    on:mouseenter=move |_| { if desktop_hover() && !hover_dismissed.get_untracked() { open.set(true); } }
                    on:mousemove=move |e| {
                        // Layout/scroll anchoring can synthesize enter events on
                        // dismissal; only an actual pointer move can reopen it.
                        if desktop_hover() && (e.movement_x()!=0 || e.movement_y()!=0) { hover_dismissed.set(false); open.set(true); }
                    }
                    on:click=move |e| {
                        e.stop_propagation();
                        let next = !pinned.get_untracked();
                        pinned.set(next);
                        hover_dismissed.set(!next);
                        open.set(next);
                    }>
                    <span aria-hidden="true">"ⓘ"</span>{(!compact).then(||view!{<span>"参数"</span>})}
                </button>
            </div>
            <div class="model-parameter-panel" id=panel_id role="region" aria-label=title tabindex="0" hidden=move ||!open.get()>
                <dl>{lines.into_iter().map(|(label,value)|view!{<div><dt>{label}</dt><dd>{value}</dd></div>}).collect_view()}</dl>
            </div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn compact_parameter_lines_keeps_only_the_five_key_fields() {
        let lines = compact_parameter_lines(&json!({
            "context_window": 1050000,
            "max_input_tokens": 922000,
            "output_parameters": [{"field": "max_output_tokens", "max_tokens": 128000}],
            "reasoning": {"levels": ["low", "medium", "high"]},
            "protocols": ["responses", "chat"]
        }));
        assert_eq!(lines, vec![
            ("上下文窗口".into(), "1050000 Token".into()),
            ("最大输入".into(), "922000 Token".into()),
            ("最大输出".into(), "128000 Token".into()),
            ("推理档位".into(), "low / medium / high".into()),
            ("调用协议".into(), "Responses / Chat Completions".into()),
        ]);
        let empty = compact_parameter_lines(&json!({}));
        assert_eq!(empty.len(), 5);
        assert!(empty.iter().all(|(_, v)| v == "未知"));
    }

    #[test]
    fn manual_context_does_not_hide_a_smaller_source_window() {
        let lines=parameter_lines(&json!({"context_window":1050000,"context_limits":{"manual":1050000,"source_declared":500000}}));
        assert!(lines.contains(&("人工上下文设置".into(),"1050000 Token".into())));
        assert!(lines.contains(&("来源上下文声明".into(),"500000 Token".into())));
    }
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
    #[test]
    fn qwen_keeps_all_six_known_mode_rows_without_inventing_unknown_modes() {
        let lines = parameter_lines(&json!({"kind":"chat","max_input_tokens":{"thinking_on":983616,"thinking_off":991808},
            "output_limits":{"max_tokens":{"thinking_on":131072,"thinking_off":131072,"semantics":"answer_only"},
                "max_completion_tokens":{"thinking_on":131072,"thinking_off":131072,"semantics":"total_output"}}}));
        assert_eq!(lines.iter().filter(|(label,_)|label.starts_with("开启思考 ·")||label.starts_with("关闭思考 ·")).count(),6);
        assert!(lines.contains(&("关闭思考 · max_completion_tokens".into(),"131072 Token（思考与回答总量）".into())));
        let partial = parameter_lines(&json!({"kind":"chat","output_limits":{"max_tokens":{"thinking_on":64,"semantics":"answer_only"}}}));
        assert!(partial.contains(&("开启思考 · max_tokens".into(),"64 Token（仅回答）".into())));
        assert!(!partial.iter().any(|(label,_)|label.starts_with("关闭思考 ·")),"a missing mode is not a declared output bound");
    }

    #[test]
    fn generic_generation_separates_native_caps_declarations_reservations_and_usage_references() {
        let lines = parameter_lines(&json!({"kind":"chat","protocol":"responses","context_window":128000,
            "source_limits":{"max_input_tokens":32000,"max_output_tokens":9000},
            "admission_bounds":{"max_input_tokens":30000,"max_output_tokens":12000},
            "usage_references":{"input_tokens":700,"output_tokens":800},
            "output_parameters":[{"field":"max_output_tokens","max_tokens":4096,"semantics":"total_output","source":"source_declared"}]}));
        assert!(lines.contains(&("来源协议".into(),"Responses".into())));
        assert!(lines.contains(&("原生输出参数 · max_output_tokens".into(),"4096 Token（思考与回答总量；来源声明）".into())));
        assert!(lines.contains(&("目录输入/上下文声明".into(),"32000 Token".into())));
        assert!(lines.contains(&("目录输出声明（非原生参数上限）".into(),"9000 Token".into())));
        assert!(lines.contains(&("本地输出预留边界（非上游参数）".into(),"12000 Token".into())));
        assert!(lines.contains(&("输入用量参考（非上限）".into(),"700 Token".into())));
        assert!(lines.contains(&("输出用量参考（非上限）".into(),"800 Token".into())));
        assert!(!lines.iter().any(|(label,_)|label.contains("开启思考")||label.contains("关闭思考")));
    }

    #[test]
    fn non_generation_kinds_show_applicable_metrics_without_text_output_or_reasoning_controls() {
        for kind in ["embeddings","rerank","tools","audio","asr","tts","image","video"] {
            let lines = parameter_lines(&json!({"kind":kind,"context_window":8192,"protocols":["chat"],
                "metrics":{"embedding_dimensions":{"value":1024,"unit":"dimension"},"n_embd":{"value":2048,"unit":"dimension"}},
                "usage_references":{"input_tokens":8192,"output_tokens":0},
                "output_limits":{"max_tokens":{"thinking_on":128,"thinking_off":64}},
                "output_parameters":[{"field":"max_tokens","max_tokens":128}],
                "admission_bounds":{"max_output_tokens":512},"source_limits":{"max_input_tokens":4096,"max_output_tokens":256},
                "reasoning":{"levels":["high"],"effort_wire":"reasoning_effort","default_effort":"high"}}));
            assert!(lines.contains(&("模型用途".into(),kind_label(kind).into())));
            assert!(lines.contains(&("向量输出维度".into(),"1024 维".into())));
            assert!(lines.contains(&("目录输入/上下文声明".into(),"4096 Token".into())));
            assert!(!lines.iter().any(|(label,_)|label=="来源协议"));
            assert!(lines.contains(&("尚未声明".into(),"输入上限".into())));
            assert!(!format!("{lines:?}").contains("2048"),"n_embd does not establish API output dimensions");
            assert!(!lines.iter().any(|(label,_)|label.contains("思考")||label.contains("推理")||label.contains("原生输出")||label.contains("输出预留")||label.contains("目录输出声明")));
            assert!(lines.contains(&("输出用量参考（非上限）".into(),"0 Token".into())));
        }
    }

    #[test]
    fn unknown_metadata_is_compact_and_usage_references_never_supply_missing_caps() {
        let lines = parameter_lines(&json!({"kind":"chat","usage_references":{"input_tokens":32000,"output_tokens":1024},
            "output_parameters":[{"field":"max_tokens","max_tokens":null}],"metrics":{"embedding_dimensions":{"value":0,"unit":"dimension"}}}));
        assert_eq!(lines.iter().filter(|(label,_)|label=="尚未声明").count(),1);
        assert!(lines.contains(&("尚未声明".into(),"输入上限、原生输出参数上限、推理档位".into())));
        assert!(!lines.iter().any(|(label,_)|label.starts_with("开启思考 ·")||label.starts_with("关闭思考 ·")||label.starts_with("原生输出参数 ·")));
        assert!(lines.len()<=6,"unknowns should not turn into six repetitive mode rows");
    }

    #[test]
    fn differing_anonymous_sources_keep_known_values_and_missing_declarations_separate() {
        let known = json!({"kind":"chat","context_window":64000,"max_input_tokens":32000,
            "output_parameters":[{"field":"max_output_tokens","max_tokens":4096,"semantics":"total_output","source":"source_declared"}]});
        let unknown = json!({"kind":"chat","context_window":null});
        let lines = parameter_lines(&json!({"kind":"chat","context_window":null,"evidence":{"source":"multiple_sources"},
            "source_variants":[known.clone(),unknown,known]}));
        assert_eq!(lines[0],("上下文窗口".into(),"未知".into()),"known source must not overwrite an unknown public aggregate");
        assert!(lines.contains(&("来源 1 · 上下文窗口".into(),"64000 Token".into())));
        assert!(lines.contains(&("来源 2 · 上下文窗口".into(),"未知".into())));
        assert!(lines.contains(&("来源 2 · 尚未声明".into(),"输入上限、原生输出参数上限、推理档位".into())));
        assert!(!lines.iter().any(|(label,_)|label.starts_with("来源 3 ·")),"identical source projections need not repeat");
        assert!(!lines.iter().any(|(label,_)|label.starts_with("来源 2 · 原生输出参数")));
    }

    #[test]
    fn media_metrics_keep_their_own_units_and_ignore_invalid_or_unapproved_fields() {
        let lines = parameter_lines(&json!({"kind":"audio","metrics":{
            "max_audio_duration_seconds":{"value":300,"unit":"second"},
            "image_width":{"value":1024,"unit":"pixel"},
            "unknown_capacity":{"value":500000,"unit":"token"},
            "max_documents":{"value":-1,"unit":"document"},
            "embedding_dimensions":{"value":2048,"unit":"private_unit"}}}));
        assert!(lines.contains(&("最大音频时长".into(),"300 秒".into())));
        assert!(lines.contains(&("图像宽度".into(),"1024 像素".into())));
        let text = format!("{lines:?}");
        for invalid in ["500000","-1","2048","private_unit"] { assert!(!text.contains(invalid)); }
    }

    #[test]
    fn generic_object_input_and_multiple_native_protocols_do_not_require_qwen_mode_outputs() {
        let lines = parameter_lines(&json!({"kind":"chat","protocol":"chat","protocols":["chat","responses"],
            "max_input_tokens":{"thinking_on":64000,"thinking_off":64000},
            "output_parameters":[{"field":"max_output_tokens","max_tokens":4096,"semantics":"total_output","source":"official_documentation"}]}));
        assert!(lines.contains(&("最大输入".into(),"64000 Token".into())));
        assert!(lines.contains(&("来源协议".into(),"Chat Completions / Responses".into())));
        assert!(!lines.iter().any(|(label,_)|label.starts_with("开启思考 ·")||label.starts_with("关闭思考 ·")));
        let different=parameter_lines(&json!({"kind":"chat","max_input_tokens":{"thinking_on":32000,"thinking_off":64000}}));
        assert!(different.contains(&("开启思考 · 最大输入".into(),"32000 Token".into())));
        assert!(different.contains(&("关闭思考 · 最大输入".into(),"64000 Token".into())));
        assert!(!different.iter().any(|(label,_)|label.ends_with("max_tokens")||label.ends_with("max_completion_tokens")),"input declarations cannot invent native output parameters");
    }

}
