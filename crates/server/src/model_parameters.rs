//! Public model parameters: one permission-filtered projection for browser and API.
//! No source identities, URLs, credentials, runtime templates or internal targets.
use crate::{db::{self,channels,identity::AuthContext,model_routes::NameRoute},gateway,model_registry,model_specifications,parameter_contracts,parameter_contracts_china,protocol::Protocol,routes::ApiError};
use rusqlite::Connection;
use serde_json::{json,Value};

pub(crate) fn unknown(dynamic:bool)->Value {
    json!({"context_window":null,"max_input_tokens":{"thinking_on":null,"thinking_off":null},
        "output_limits":{"max_tokens":{"thinking_on":null,"thinking_off":null,"semantics":null},"max_completion_tokens":{"thinking_on":null,"thinking_off":null,"semantics":null}},
        "reasoning":{"levels":[],"default_effort":null,"upstream_default":null,"thinking_modes":[],"effort_wire":null,"status":"unknown"},
        "constraints":if dynamic{vec!["该入口会动态选择模型或内部目标，无法提供一份固定参数；未显示的参数保持未知。"]}else{vec!["尚无足够一致的参数依据；未知值不代表不支持。"]},
        "evidence":{"source":if dynamic{"dynamic"}else{"unknown"},"live_capacity_verified":false}})
}

pub(crate) fn for_route(c:&Connection,auth:&AuthContext,route:&NameRoute,all:&[channels::ChannelRow])->Result<Value,ApiError>{
    for_scope(c,Some(auth),route,all)
}

/// Called only behind management authentication; the administrator sees the
/// complete currently usable route, without inventing a user/key identity.
pub(crate) fn for_admin_route(c:&Connection,route:&NameRoute,all:&[channels::ChannelRow])->Result<Value,ApiError>{
    for_scope(c,None,route,all)
}

fn for_scope(c:&Connection,auth:Option<&AuthContext>,route:&NameRoute,all:&[channels::ChannelRow])->Result<Value,ApiError>{
    let mut rows=Vec::new();
    for channel in all.iter().filter(|channel|route.channels.contains(&channel.id)) {
        if let Some(auth)=auth {if !gateway::permitted_candidate(c,auth,&route.name,channel.id.0)?{continue;}}
        for mapping in channel.models.iter().filter(|mapping|mapping.enabled&&tokengo_shared::same_model_name(&mapping.model,&route.name)) {
            rows.push(for_mapping(c,channel,mapping)?);
        }
    }
    let Some(mut result)=rows.first().cloned() else{return Ok(unknown(false));};
    for row in rows.iter().skip(1){merge(&mut result,row,"");}
    if result["output_limits"]["max_tokens"]["semantics"].is_null(){
        result["output_limits"]["max_tokens"]["thinking_on"]=Value::Null;
        result["output_limits"]["max_tokens"]["thinking_off"]=Value::Null;
    }
    if result["output_limits"]["max_completion_tokens"]["semantics"].is_null(){
        result["output_limits"]["max_completion_tokens"]["thinking_on"]=Value::Null;
        result["output_limits"]["max_completion_tokens"]["thinking_off"]=Value::Null;
    }
    if rows.len()>1 && rows.iter().skip(1).any(|row|row!=&rows[0]) {
        result["evidence"]["source"]=json!("multiple_sources");
        let mut constraints=Vec::<String>::new();
        for row in &rows {for text in row["constraints"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            if !constraints.iter().any(|old|old==text){constraints.push(text.to_owned());}
        }}
        constraints.push("可用来源的参数或限制不完全一致；仅显示共同明确的数值和推理档位，其余保持未知。请求应满足所有可用来源的已知限制。".into());
        result["constraints"]=json!(constraints);
    }
    Ok(result)
}

fn for_mapping(c:&Connection,channel:&channels::ChannelRow,mapping:&channels::ModelMapping)->Result<Value,ApiError>{
    let upstream=model_registry::upstream(mapping);
    let config=crate::protocol_config::load(c,channel.id.0)?;
    let protocol=config.native.first().copied().unwrap_or(Protocol::Chat);
    let is_oauth:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM oauth_channel_bindings WHERE channel_id=?1)",[channel.id.0],|row|row.get(0)).map_err(db::DbError::from)?;
    let ctx=parameter_contracts::Context{base_url:&channel.base_url,model:upstream,protocol,api_version:None,is_oauth,profile_override:config.parameter_profile.as_deref()};
    let on=parameter_contracts_china::documented_qwen_limits(&ctx,&json!({"enable_thinking":true}));
    let off=parameter_contracts_china::documented_qwen_limits(&ctx,&json!({"enable_thinking":false}));
    let specification=model_specifications::for_mapping(c,channel,mapping)?.public();
    let manual=model_registry::context_override(c,channel.id,mapping)?;
    let catalog=db::catalog::routing_entries(c,channel.id,&[mapping.model.as_str(),upstream])?;
    let declared=crate::capability_detector::mapped_context(&catalog,mapping);
    let context=manual.or(declared).or_else(||specification.as_ref().and_then(|spec|spec.context_window)).or(on.map(|limits|limits.context_window));
    let caps=crate::reasoning_capabilities::for_loaded_mapping(c,channel.id.0,mapping)?;
    let mut result=unknown(false);
    result["context_window"]=json!(context);
    result["reasoning"]=json!({"levels":if caps.status=="supported"{caps.levels.clone()}else{vec![]},"default_effort":caps.default_effort,"upstream_default":caps.upstream_default,"thinking_modes":caps.thinking_modes,"effort_wire":caps.effort_wire,"status":caps.status});
    let context_source=if manual.is_some(){"manual"}else if declared.is_some(){"source_declared"}else if specification.as_ref().and_then(|spec|spec.context_window).is_some(){"model_specification"}else if on.is_some(){"official_documentation"}else{"unknown"};
    let mut source=if on.is_some(){
        if manual.is_some() || declared.is_some() || caps.source=="user_confirmed"
            || specification.as_ref().is_some_and(|spec|spec.origin=="maintained") {"multiple_sources"}else{"official_documentation"}
    }else if context.is_some(){context_source}else if caps.source=="user_confirmed"{"manual"}else if caps.status=="supported"{"source_declared"}else{"unknown"};
    let mut constraints=Vec::<String>::new();
    if let (Some(on),Some(off))=(on,off){
        let on_execution=crate::routes::model_limits::effective_context_for_request(c,channel.id.0,&mapping.model,upstream,config.context_bounds(),Some(&ctx),&json!({"enable_thinking":true}))?;
        let off_execution=crate::routes::model_limits::effective_context_for_request(c,channel.id.0,&mapping.model,upstream,config.context_bounds(),Some(&ctx),&json!({"enable_thinking":false}))?;
        result["max_input_tokens"]=json!({"thinking_on":on_execution.map(|value|value.0.min(on.max_input_tokens).min(context.unwrap_or(i64::MAX))),"thinking_off":off_execution.map(|value|value.0.min(off.max_input_tokens).min(context.unwrap_or(i64::MAX)))});
        result["output_limits"]=json!({"max_tokens":{"thinking_on":on.max_tokens,"thinking_off":off.max_tokens,"semantics":if upstream=="qwen4-max"{"total_output"}else{"answer_only"}},
            "max_completion_tokens":{"thinking_on":on.max_completion_tokens,"thinking_off":off.max_completion_tokens,"semantics":"total_output"}});
        constraints.push("reasoning_effort 与 thinking_budget 不能同时设置；none 表示关闭思考，省略则沿用默认。".into());
        constraints.push(if upstream=="qwen4-max"{"max_tokens 与 max_completion_tokens 均包含思考和回答的总量。"}else{"max_tokens 只限制回答；max_completion_tokens 限制思考与回答总量，两者不能随意互换。"}.into());
        constraints.push("tool_choice=required 不受支持；指定工具调用需要明确关闭思考。".into());
        if !parameter_contracts_china::describe(&ctx)["source_observed_constraints"].is_null(){constraints.push("enable_thinking=false 时，reasoning_effort 只能省略或设为 none。".into());}
    } else {
        let supplied=crate::routes::model_limits::saved_limits(c,channel.id.0,&mapping.model,upstream)?
            .and_then(|limits|limits.max_input_tokens).filter(|value|*value>0);
        let specification_input=specification.as_ref().and_then(|spec|spec.max_input_tokens).filter(|value|*value>0);
        if let Some(input)=supplied.or(specification_input){
            let input=input.min(context.unwrap_or(i64::MAX));
            result["max_input_tokens"]=json!({"thinking_on":input,"thinking_off":input});
            source=if supplied.is_some(){"source_declared"}else{"model_specification"};
            if context.is_some() && context_source!=source {source="multiple_sources";}
            constraints.push("最大输入采用未区分思考模式的已保存通用上限；具体模式仍可能有更小限制，不能据此推断支持思考。".into());
        }
    }
    if declared.is_some() && manual.is_none() && on.is_some(){constraints.push("上下文采用已保存的来源声明，可能小于供应方文档标称值；文档参数不冒充当前来源实测。".into());}
    if let Some((input,output))=config.context_bounds(){
        constraints.push(format!("某个可用来源另有本地预留配置：输入 {input} tokens、总输出 {output} tokens；不等同于上游 API 字段上限。"));
        if on.is_some() || context.is_some() || result["max_input_tokens"]["thinking_on"].is_number(){source="multiple_sources";}else{source="manual";}
    }
    if manual.is_some() && on.is_some(){source="multiple_sources";constraints.push("当前接入的人工确认上下文优先；标称值不代表容量实测。".into());}
    if caps.status=="supported" {
        let reasoning_source=match caps.source.as_str(){"official_documentation"=>"official_documentation","user_confirmed"=>"manual",_=>"source_declared"};
        if source=="unknown"{source=reasoning_source;}else if source!=reasoning_source{source="multiple_sources";}
    }
    if constraints.is_empty(){constraints.push("参数来自已保存的规格或来源声明；未知值不代表不支持，亦不代表已通过当前来源的调用验证。".into());}
    result["context_evidence"]=json!({"source":context_source,"live_capacity_verified":false});
    result["constraints"]=json!(constraints);
    result["evidence"]=json!({"source":source,"live_capacity_verified":false});
    Ok(result)
}

/// Scalars must agree, lists are intersected, and missing evidence remains null.
fn merge(left:&mut Value,right:&Value,key:&str){
    if key=="levels" || key=="thinking_modes" {
        if let (Some(a),Some(b))=(left.as_array_mut(),right.as_array()){a.retain(|value|b.contains(value));}else{*left=json!([]);}
        return;
    }
    if key=="constraints" {return;}
    if let (Some(a),Some(b))=(left.as_object_mut(),right.as_object()){
        for (name,value) in a.iter_mut(){match b.get(name){Some(other)=>merge(value,other,name),None=>*value=Value::Null,}}
    }else if *left!=*right{*left=Value::Null;}
}
