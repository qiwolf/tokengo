//! Public model parameters: one permission-filtered projection for browser and API.
//! No source identities, URLs, credentials, runtime templates or internal targets.
use crate::{db::{self,channels,identity::AuthContext,model_routes::NameRoute},gateway,model_registry,model_specifications,parameter_contracts,parameter_contracts_china,protocol::Protocol,routes::ApiError};
use rusqlite::Connection;
use serde_json::{json,Value};

pub(crate) fn unknown(dynamic:bool)->Value {
    json!({"kind":null,"protocol":null,"protocols":[],"context_limits":{"manual":null,"source_declared":null},"usage_references":{"input_tokens":null,"output_tokens":null},"metrics":{},
        "source_limits":{"max_input_tokens":null,"max_output_tokens":null},"admission_bounds":{"max_input_tokens":null,"max_output_tokens":null},
        "output_parameters":[],"source_variants":[],"context_window":null,"max_input_tokens":{"thinking_on":null,"thinking_off":null},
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
    // Variants carry only public parameter facts, never a source label or target.
    if rows.len()>1 {
        let mut variants=Vec::new();
        for row in &rows {
            let mut variant=serde_json::Map::new();
            for key in ["protocol","protocols","kind","context_window","context_limits","context_evidence","max_input_tokens","output_limits","output_parameters","source_limits","admission_bounds","usage_references","metrics","reasoning","evidence"] {
                variant.insert(key.to_owned(),row[key].clone());
            }
            let variant=Value::Object(variant);
            if !variants.contains(&variant){variants.push(variant);}
        }
        result["source_variants"]=json!(variants);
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
    let supplier=crate::routes::model_limits::saved_limits(c,channel.id.0,&mapping.model,upstream)?;
    let supplier_input=supplier.as_ref().and_then(|limits|limits.max_input_tokens).filter(|value|*value>0);
    let supplier_output=supplier.as_ref().and_then(|limits|limits.max_output_tokens).filter(|value|*value>0);
    let admission=if is_oauth {crate::oauth::context_bounds(c,channel.id.0).map_err(|_|ApiError::internal("Unable to load source context bounds"))?}else{config.context_bounds()};
    let context=manual.or(declared).or_else(||specification.as_ref().and_then(|spec|spec.context_window)).or(on.map(|limits|limits.context_window));
    let caps=crate::reasoning_capabilities::for_loaded_mapping(c,channel.id.0,mapping)?;
    let mut result=unknown(false);
    result["context_window"]=json!(context);
    result["context_limits"]=json!({"manual":manual,"source_declared":declared});
    let catalog_kind=catalog.iter().filter_map(|entry|entry.kind.as_deref()).filter(|kind|matches!(*kind,"chat"|"embeddings"|"rerank"|"image"|"video"|"audio"|"asr"|"tts"|"tools")).next();
    let recorded_kind=db::kinds::get(c,&mapping.model)?.map(|entry|entry.kind.as_str().to_owned()).filter(|kind|!kind.is_empty()&&kind!="unknown");
    result["kind"]=json!(specification.as_ref().map(|spec|spec.kind.as_str()).filter(|kind|*kind!="unknown").or(recorded_kind.as_deref()).or(catalog_kind).or(on.map(|_|"chat")));
    result["protocol"]=json!(match protocol{Protocol::Chat=>"chat",Protocol::Responses=>"responses",Protocol::Messages=>"messages"});
    if let Some(spec)=&specification {
        result["usage_references"]=json!({"input_tokens":spec.input_usage_reference,"output_tokens":spec.output_usage_reference});
        result["metrics"]=json!(spec.metrics);
    }
    result["source_limits"]=json!({"max_input_tokens":supplier_input,"max_output_tokens":supplier_output});
    result["admission_bounds"]=json!({"max_input_tokens":admission.map(|pair|pair.0),"max_output_tokens":admission.map(|pair|pair.1)});
    result["protocols"]=json!(config.native.iter().map(|protocol|match protocol{Protocol::Chat=>"chat",Protocol::Responses=>"responses",Protocol::Messages=>"messages"}).collect::<Vec<_>>());
    let mut output_parameters=Vec::new();
    for protocol in &config.native {
        let native_ctx=parameter_contracts::Context{protocol:*protocol,..ctx};
        for item in documented_output_parameters(&native_ctx).as_array().into_iter().flatten() {
            if !output_parameters.contains(item){output_parameters.push(item.clone());}
        }
    }
    result["output_parameters"]=json!(output_parameters);
    result["reasoning"]=json!({"levels":if caps.status=="supported"{caps.levels.clone()}else{vec![]},"default_effort":caps.default_effort,"upstream_default":caps.upstream_default,"thinking_modes":caps.thinking_modes,"effort_wire":caps.effort_wire,"status":caps.status});
    let context_source=if manual.is_some(){"manual"}else if declared.is_some(){"source_declared"}else if specification.as_ref().and_then(|spec|spec.context_window).is_some(){"model_specification"}else if on.is_some(){"official_documentation"}else{"unknown"};
    let mut source=if on.is_some(){
        if manual.is_some() || declared.is_some() || caps.source=="user_confirmed"
            || specification.as_ref().is_some_and(|spec|spec.origin=="maintained") {"multiple_sources"}else{"official_documentation"}
    }else if context.is_some(){context_source}else if caps.source=="user_confirmed"{"manual"}else if caps.status=="supported"{"source_declared"}else{"unknown"};
    let mut constraints=Vec::<String>::new();
    if let (Some(manual),Some(declared))=(manual,declared) {
        if manual>declared {constraints.push("人工上下文设置高于来源目录声明；当前配置不代表供应方保证可用的窗口，手工配置客户端时应核对来源声明。".into());}
    }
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
        let specification_input=specification.as_ref().and_then(|spec|spec.max_input_tokens).filter(|value|*value>0);
        // Discovery normalizes context and input into the same legacy slot.
        // Keep it in source_limits, without inventing an independent input cap.
        if let Some(input)=specification_input{
            let input=input.min(context.unwrap_or(i64::MAX));
            result["max_input_tokens"]=json!({"thinking_on":input,"thinking_off":input});
            source="model_specification";
            if context.is_some() && context_source!=source {source="multiple_sources";}
            constraints.push("最大输入采用未区分思考模式的已保存通用上限；具体模式仍可能有更小限制，不能据此推断支持思考。".into());
        }
    }
    if declared.is_some() && manual.is_none() && on.is_some(){constraints.push("上下文采用已保存的来源声明，可能小于供应方文档标称值；文档参数不冒充当前来源实测。".into());}
    if supplier_input.is_some() || supplier_output.is_some(){
        constraints.push("来源上限是供应目录的规范化声明；输入值可能来自上下文字段，不证明供应方单独声明了最大输入，也不是容量实测或原生 API 字段上限。".into());
        if source=="unknown"{source="source_declared";}
    }
    if !result["output_parameters"].as_array().is_none_or(|items|items.is_empty()) {
        if source=="unknown"{source="official_documentation";}else if source!="official_documentation"{source="multiple_sources";}
        if parameter_contracts::provider(&ctx)=="deepseek" {
            constraints.push("max_tokens 限制单次生成步骤的思考与回答总量；多步骤工具调用不能据此视为整个任务仅有同一总输出额度。".into());
        }
    }
    if let Some((input,output))=admission{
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

/// Only exact official API endpoints and exact existing contract models supply
/// API field ceilings. A configured relay profile does not attest its capacity.
fn documented_output_parameters(ctx:&parameter_contracts::Context<'_>)->Value {
    if ctx.is_oauth{return json!([]);}
    let endpoint=parameter_contracts::Context{base_url:ctx.base_url,model:ctx.model,protocol:ctx.protocol,api_version:ctx.api_version,is_oauth:false,profile_override:None};
    let provider=parameter_contracts::provider(ctx);
    if parameter_contracts::provider(&endpoint)!=provider{return json!([]);}
    match (provider,ctx.protocol,ctx.model) {
        ("deepseek",Protocol::Chat,"deepseek-flash")=>json!([{"field":"max_tokens","max_tokens":393216,"semantics":"total_output","source":"official_documentation"}]),
        // 2026-11-30 official model/API documents also cover the three newer
        // exact IDs; this read-only projection does not widen request validators.
        ("openai",protocol,"gpt-6-astra"|"gpt-6.1-sol"|"gpt-6-sol"|"gpt-6-luna"|"gpt-6.1-terra"|"gpt-6.2-astra"|"gpt-6.2-sol") if matches!(protocol,Protocol::Chat|Protocol::Responses)=>
            json!([{"field":if protocol==Protocol::Chat{"max_completion_tokens"}else{"max_output_tokens"},"max_tokens":128000,"semantics":"total_output","source":"official_documentation"}]),
        _=>json!([]),
    }
}

/// Scalars must agree, lists are intersected, and missing evidence remains null.
fn merge(left:&mut Value,right:&Value,key:&str){
    if key=="levels" || key=="thinking_modes" || key=="output_parameters" || key=="protocols" {
        if let (Some(a),Some(b))=(left.as_array_mut(),right.as_array()){a.retain(|value|b.contains(value));}else{*left=json!([]);}
        return;
    }
    if key=="constraints" || key=="source_variants" {return;}
    if key=="metrics" {
        if let (Some(a),Some(b))=(left.as_object_mut(),right.as_object()){a.retain(|name,value|b.get(name)==Some(value));}else{*left=json!({});}
        return;
    }
    if let (Some(a),Some(b))=(left.as_object_mut(),right.as_object()){
        for (name,value) in a.iter_mut(){match b.get(name){Some(other)=>merge(value,other,name),None=>*value=Value::Null,}}
    }else if *left!=*right{*left=Value::Null;}
}

#[cfg(test)]
mod generic_projection_tests {
    use super::*;
    use sha2::{Digest,Sha256};
    use tokengo_shared::ChannelId;

    #[test]
    fn recorded_task_kind_applies_without_a_matching_model_specification(){
        let(c,id)=fixture("https://relay.invalid/v1","unregistered-target");
        db::kinds::set(&c,"public-alias",tokengo_shared::ModelKind::Embeddings).unwrap();
        assert_eq!(projected(&c,id)["kind"],"embeddings");
    }

    fn fixture(url:&str,upstream:&str)->(Connection,i64){
        let c=db::open_in_memory().unwrap();
        let id=channels::create(&c,&channels::NewChannel{name:"private-source-label".into(),base_url:url.into(),enabled:true,unwrap_envelope:false,max_concurrent:0}).unwrap().0;
        channels::set_models(&c,ChannelId(id),&[channels::ModelMapping::new("public-alias",Some(upstream.into()),false)]).unwrap();(c,id)
    }
    fn projected(c:&Connection,id:i64)->Value{
        let row=channels::get(c,ChannelId(id)).unwrap().unwrap();for_mapping(c,&row,&row.models[0]).unwrap()
    }
    fn claim(c:&Connection,id:i64,input:i64,output:i64){
        let generation:i64=c.query_row("SELECT binding_generation FROM channels WHERE id=?1",[id],|r|r.get(0)).unwrap();
        let upstream=channels::get(c,ChannelId(id)).unwrap().unwrap().models[0].upstream.clone().unwrap();
        let value=json!({"identity":crate::reasoning_capabilities::fingerprint(c,id).unwrap(),"binding_generation":generation,
            "declaration":{"channel_id":id,"model":"public-alias","upstream_model":upstream,"limits":{"max_input_tokens":input,"max_output_tokens":output},"source_url":"https://private-source.invalid/models","discovered_at_ms":db::now_ms(),"status":"supplier_declared","model_matched":true,"note":"fixture"}});
        let key=format!("model_limits_discovery_v1:{id}:{}",hex::encode(Sha256::digest(tokengo_shared::normalize_model_name("public-alias").as_bytes())));
        db::settings::set(c,&key,&value.to_string()).unwrap();
    }
    #[test]
    fn generic_metadata_separates_usage_references_configured_bounds_and_api_caps(){
        let(c,id)=fixture("https://relay.invalid/v1","upstream-secret");
        crate::protocol_config::save(&c,id,&crate::protocol_config::Capabilities{max_input_tokens:Some(32000),max_output_tokens:Some(8000),..Default::default()}).unwrap();
        c.execute("INSERT INTO model_specifications(model_id,provider_id,source_url,specification) VALUES('upstream-secret',NULL,NULL,?1)",[json!({"kind":"embeddings","context_window":64000,"max_input_tokens":50000,"input_usage_reference":12000,"output_usage_reference":0,"metrics":{"embedding_dimensions":{"value":1024,"unit":"dimension"}},"origin":"maintained"}).to_string()]).unwrap();
        let p=projected(&c,id);
        assert_eq!(p["kind"],"embeddings");assert_eq!(p["usage_references"],json!({"input_tokens":12000,"output_tokens":0}));
        assert_eq!(p["metrics"]["embedding_dimensions"]["value"],1024);
        assert_eq!(p["admission_bounds"],json!({"max_input_tokens":32000,"max_output_tokens":8000}));
        assert_eq!(p["protocol"],"chat");assert_eq!(p["output_parameters"],json!([]));
        assert_eq!(p["source_limits"],json!({"max_input_tokens":null,"max_output_tokens":null}));
    }
    #[test]
    fn generic_supplier_bounds_are_identity_scoped_and_remain_distinct_from_hard_caps(){
        let(c,id)=fixture("https://relay.invalid/v1","upstream-secret");claim(&c,id,1000000,384000);
        let p=projected(&c,id);assert!(p["context_window"].is_null());assert_eq!(p["context_evidence"]["source"],"unknown");
        assert!(p["max_input_tokens"]["thinking_on"].is_null(),"a normalized catalog context is not an independent input cap");
        assert_eq!(p["source_limits"],json!({"max_input_tokens":1000000,"max_output_tokens":384000}));assert_eq!(p["output_parameters"],json!([]));
        assert!(p["constraints"].as_array().unwrap().iter().any(|s|s.as_str().unwrap().contains("规范化")));
        c.execute("UPDATE channels SET base_url='https://changed.invalid/v1' WHERE id=?1",[id]).unwrap();let expired=projected(&c,id);
        assert!(expired["source_limits"]["max_output_tokens"].is_null());assert!(expired["context_window"].is_null());
    }
    #[test]
    fn generic_api_caps_are_exact_contracts_and_do_not_follow_relay_names(){
        let(c,id)=fixture("https://api.deepseek.com/v1","deepseek-flash");let p=projected(&c,id);
        assert_eq!(p["output_parameters"],json!([{"field":"max_tokens","max_tokens":393216,"semantics":"total_output","source":"official_documentation"}]));
        assert!(p["constraints"].as_array().unwrap().iter().any(|s|s.as_str().unwrap().contains("单次生成步骤")));
        let(c,id)=fixture("https://api.openai.com/v1","gpt-6.1-sol");
        crate::protocol_config::save(&c,id,&crate::protocol_config::Capabilities{native:vec![Protocol::Responses],..Default::default()}).unwrap();
        assert_eq!(projected(&c,id)["output_parameters"],json!([{"field":"max_output_tokens","max_tokens":128000,"semantics":"total_output","source":"official_documentation"}]));
        crate::protocol_config::save(&c,id,&crate::protocol_config::Capabilities{native:vec![Protocol::Chat,Protocol::Responses],..Default::default()}).unwrap();
        let multi=projected(&c,id);assert_eq!(multi["protocol"],"chat");assert_eq!(multi["protocols"],json!(["chat","responses"]));
        assert_eq!(multi["output_parameters"],json!([
            {"field":"max_completion_tokens","max_tokens":128000,"semantics":"total_output","source":"official_documentation"},
            {"field":"max_output_tokens","max_tokens":128000,"semantics":"total_output","source":"official_documentation"}]));
        for model in ["gpt-6.1-terra","gpt-6.2-astra","gpt-6.2-sol"] {
            channels::set_models(&c,ChannelId(id),&[channels::ModelMapping::new("public-alias",Some(model.into()),false)]).unwrap();
            assert_eq!(projected(&c,id)["output_parameters"],multi["output_parameters"]);
        }
        let(c,id)=fixture("https://relay.invalid/v1","gpt-6.1-sol");assert_eq!(projected(&c,id)["output_parameters"],json!([]));
    }
    #[test]
    fn generic_oauth_uses_binding_admission_but_account_catalog_context_without_api_caps(){
        let(c,id)=fixture("https://api.openai.com/v1","gpt-6.1-sol");
        crate::protocol_config::save(&c,id,&crate::protocol_config::Capabilities{native:vec![Protocol::Responses],max_input_tokens:Some(2_000_000),max_output_tokens:Some(600_000),..Default::default()}).unwrap();
        c.execute("INSERT INTO oauth_accounts(label,issuer,subject,client_id,status,scopes_json,expires_at,earliest_refresh_at) VALUES('private-oauth','https://issuer.invalid','private-subject','fixture-client','active','[]',9999999999999,0)",[]).unwrap();
        let account=c.last_insert_rowid();
        c.execute("INSERT INTO oauth_channel_bindings(channel_id,account_id,max_input_tokens,max_output_tokens) VALUES(?1,?2,922000,128000)",rusqlite::params![id,account]).unwrap();
        db::catalog::replace(&c,ChannelId(id),&crate::upstream::parse_model_catalog(r#"{"data":[{"id":"gpt-6.1-sol","context_window":500000}]}"#),db::now_ms()).unwrap();
        let p=projected(&c,id);assert_eq!(p["context_window"],500000);
        assert_eq!(p["admission_bounds"],json!({"max_input_tokens":922000,"max_output_tokens":128000}));
        assert_eq!(p["output_parameters"],json!([]));assert!(p["max_input_tokens"]["thinking_on"].is_null());
        c.execute("INSERT INTO channel_context_overrides(channel_id,upstream_model,context_window) VALUES(?1,'gpt-6.1-sol',1050000)",[id]).unwrap();
        let overridden=projected(&c,id);
        assert_eq!(overridden["context_window"],1050000);
        assert_eq!(overridden["context_limits"],json!({"manual":1050000,"source_declared":500000}));
        assert!(overridden["constraints"].as_array().unwrap().iter().any(|text|text.as_str().unwrap().contains("高于来源目录")));
        let relay=parameter_contracts::Context{base_url:"https://relay.invalid/v1",model:"deepseek-flash",protocol:Protocol::Chat,api_version:None,is_oauth:false,profile_override:Some("deepseek")};
        assert_eq!(documented_output_parameters(&relay),json!([]));
    }
    #[test]
    fn generic_source_variants_do_not_replace_unknown_shared_scalars_or_reveal_identity(){
        let(c,first)=fixture("https://relay.invalid/v1","upstream-secret");claim(&c,first,1000000,384000);
        let second=channels::create(&c,&channels::NewChannel{name:"another-private-name".into(),base_url:"https://other-relay.invalid/v1".into(),enabled:true,unwrap_envelope:false,max_concurrent:0}).unwrap();
        channels::set_models(&c,second,&[channels::ModelMapping::new("public-alias",Some("secret-target".into()),false)]).unwrap();
        let route=db::model_routes::routes_for(&c,"public-alias").unwrap().unwrap();
        let all=vec![channels::get(&c,ChannelId(first)).unwrap().unwrap(),channels::get(&c,second).unwrap().unwrap()];
        let p=for_admin_route(&c,&route,&all).unwrap();assert!(p["context_window"].is_null());assert!(p["source_limits"]["max_output_tokens"].is_null());
        assert_eq!(p["source_variants"].as_array().unwrap().len(),2);
        let raw=p["source_variants"].to_string();for secret in ["private","secret-target","upstream-secret","channel_id","source_id","constraints","https"]{assert!(!raw.contains(secret),"variant leaked {secret}");}
    }
}
