//! Model-bound pricing metadata and estimate defaults.
use crate::db::{self, channels};
use crate::model_specifications::{self, compatible_kind, duration_unit};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::collections::BTreeMap;
use tokengo_shared::{same_model_name, ChannelId, ModelKind};

#[derive(Debug, Clone, Serialize)]
pub(super) struct PricingOption {
    pub channel_id:i64,
    pub model:String,
    pub upstream:String,
    pub task_type:String,
    pub task_source:String,
    pub pricing_kind:String,
    pub allowed_pricing_kinds:Vec<&'static str>,
    pub recommended_unit:Option<&'static str>,
    pub allowed_units:Vec<&'static str>,
    pub max_input_tokens:Option<i64>,
    pub max_output_tokens:Option<i64>,
    pub input_usage_reference: Option<i64>,
    pub output_usage_reference: Option<i64>,
    pub quantity_usage_references: BTreeMap<&'static str, i64>,
    pub quantity_reference_sources: BTreeMap<&'static str, &'static str>,
    pub max_audio_seconds:Option<i64>,
    pub input_bound_source:Option<&'static str>,
    pub output_bound_source:Option<&'static str>,
    pub automatic_settlement:bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub automatic_settlement_scope: Option<ImageSettlementScope>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub automatic_settlement_scopes: Vec<ImageSettlementScope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image_upstream: Option<super::openai_images::Config>,
    pub limits_discovery:Option<serde_json::Value>,
}
#[derive(Debug, Clone, Serialize)]
pub(super) struct ImageSettlementScope {
    endpoint: &'static str,
    mode: &'static str,
    size: &'static str,
    max_images: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_reference_images: Option<usize>,
}

fn usage_reference(explicit: Option<i64>, saved: Option<i64>, default: Option<i64>)
    -> Option<(i64, &'static str)>
{
    explicit.map(|value| (value, "channel_model"))
        .or_else(|| saved.map(|value| (value, "existing_price")))
        .or_else(|| default.map(|value| (value, "model_specification")))
}

fn subtype(raw:&str)->Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "asr"|"transcription"|"audio_transcription"|"speech_recognition"=>Some("asr"),
        "tts"|"speech"|"audio_speech"|"speech_synthesis"=>Some("tts"),
        _=>None,
    }
}
// Audio subtypes are not represented separately by ModelKind. Explicit identifier
// markers supply a UI recommendation only, never a provider price or capability claim.
fn audio_identifier(raw:&str)->Option<&'static str> {
    let lower=raw.to_ascii_lowercase();
    let segments=lower.split(|c:char|!c.is_ascii_alphanumeric()).collect::<Vec<_>>();
    if segments.contains(&"asr")||segments.contains(&"whisper")||lower.contains("sensevoice") {Some("asr")}
    else if segments.contains(&"tts") {Some("tts")} else {None}
}
fn task(c:&Connection,channel:ChannelId,mapping:&channels::ModelMapping)->db::Result<(String,String)> {
    let upstream=crate::model_registry::upstream(mapping);
    let declared=db::kinds::all(c)?.into_iter().find(|k|same_model_name(&k.name,&mapping.model)&&k.kind.is_set());
    let purpose=db::model_access::catalog_purpose(c,&mapping.model)?;
    let entries=db::catalog::routing_entries(c,channel,&[upstream])?;
    let claims=entries.iter().filter(|e|same_model_name(&e.model,upstream)).filter_map(|e|e.kind.as_deref()).collect::<Vec<_>>();
    // Configured presentation purpose is the administrator's current model type.
    // Older executable kinds may retain Chat for transport compatibility; that
    // must not turn an explicitly configured ASR/audio price back into tokens.
    // This precedence is billing-only and never changes the routing kind.
    if purpose=="tools" {return Ok(("tools".into(),"model_purpose".into()));}
    let mut kind=if purpose.is_empty(){declared.as_ref().map(|k|k.kind).unwrap_or(ModelKind::Unknown)}else{ModelKind::parse(&purpose)};
    let mut origin=if !purpose.is_empty(){"model_purpose"}else if declared.is_some(){"model_kind"}else{"unknown"};
    if !kind.is_set() {
        let mut kinds=Vec::new();for raw in &claims {let k=if subtype(raw).is_some(){ModelKind::Audio}else{ModelKind::parse(raw)};if k.is_set()&&!kinds.contains(&k){kinds.push(k);}}
        if kinds.len()==1{kind=kinds[0];origin="upstream_catalog";}
    }
    if kind==ModelKind::Audio {
        let mut types=claims.iter().filter_map(|v|subtype(v)).collect::<Vec<_>>();types.sort_unstable();types.dedup();
        if types.len()==1 {return Ok((types[0].into(),"upstream_catalog".into()));}
        if types.is_empty() {if let Some(t)=audio_identifier(upstream).or_else(||audio_identifier(&mapping.model)) {return Ok((t.into(),"model_identifier".into()));}}
    }
    Ok((if kind.is_set(){kind.as_str()}else{"unknown"}.into(),origin.into()))
}
pub(super) fn for_mapping(
    c: &Connection,
    source: &channels::ChannelRow,
    mapping: &channels::ModelMapping,
) -> db::Result<PricingOption> {
    let channel = source.id;
    let (mut task_type, mut task_source) = task(c, channel, mapping)?;
    let specifications = model_specifications::for_mapping(c, source, mapping)?;
    if task_type == "unknown" {
        if let Some(spec) = specifications.scoped.iter().chain(specifications.defaults.iter())
            .find(|spec| spec.kind != "unknown")
        {
            task_type = spec.kind.clone();
            task_source = "model_specification".into();
        }
    }
    let (pricing_kind,allowed_pricing_kinds,recommended_unit,allowed_units,automatic_settlement)=match task_type.as_str(){
        "chat"|"embeddings"|"rerank"=>("token",vec!["token","request"],None,vec![],true),
        "asr"=>("unit",vec!["unit"],Some("second"),vec!["second","minute","hour"],true),
        "tts"=>("unit",vec!["unit"],None,vec!["character","byte"],false),
        "image"=>("unit",vec!["unit"],Some("image"),vec!["image"],false),
        "video"=>("unit",vec!["unit"],None,vec!["video","second","minute","hour"],false),
        "audio"=>("unit",vec!["unit"],None,vec!["second","minute","hour","character","byte"],false),
        "tools"=>("request",vec!["request"],None,vec![],true),
        _=>("unknown",vec!["token","unit","request"],None,vec!["second","minute","hour","character","byte","image","video"],false),
    };
    let automatic_settlement_scope = if task_type == "image"
        && source.has_secret
        && super::images::supports_source(
            &source.base_url, &mapping.model, crate::model_registry::upstream(mapping),
        )
        && db::provider_pool::source_credential(c, channel.0)?.is_some_and(|credential| credential.enabled)
    {
        Some(ImageSettlementScope {
            endpoint: super::images::PATH,
            mode: "text_to_image",
            size: super::images::SIZE,
            max_images: super::images::IMAGE_COUNT,
            max_reference_images: None,
        })
    } else {
        None
    };
    let automatic_settlement = automatic_settlement || automatic_settlement_scope.is_some();
    let mut automatic_settlement_scopes = Vec::new();
    let priced_image_scope = match automatic_settlement_scope.as_ref() {
        Some(scope) if db::billing::unit_price(c, &mapping.model, channel.0)?.is_some_and(|price| price.unit == "image") => Some(scope),
        _ => None,
    };
    if let Some(scope) = priced_image_scope {
        let rates = db::billing::image_rates(c, channel.0)?;
        if rates.input_micro_per_image.is_some() || rates.output_2k_micro_per_image.is_some() {
            automatic_settlement_scopes.push(scope.clone());
        }
        if rates.input_micro_per_image.is_some() {
            let edit = ImageSettlementScope {
                endpoint: super::images::EDIT_PATH, mode: "image_to_image",
                size: super::images::SIZE, max_images: super::images::IMAGE_COUNT,
                max_reference_images: Some(super::images::MAX_REFERENCES),
            };
            automatic_settlement_scopes.push(edit.clone());
            if rates.output_2k_micro_per_image.is_some() {
                automatic_settlement_scopes.push(ImageSettlementScope { size: super::images::SIZE_2K, ..edit });
            }
        }
        if rates.output_2k_micro_per_image.is_some() {
            automatic_settlement_scopes.push(ImageSettlementScope { size: super::images::SIZE_2K, ..scope.clone() });
        }
    }
    let image_upstream = if task_type == "image"
        && !super::images::is_qwen_image_base(&source.base_url)
        && super::openai_images::valid_base(&source.base_url)
    {
        let config = super::openai_images::load(c, channel.0)?;
        config.enabled().then_some(config)
    } else {
        None
    };
    let automatic_settlement = automatic_settlement || (image_upstream.is_some()
        && db::billing::unit_price(c, &mapping.model, channel.0)?.is_some_and(|price| price.unit == "image"));
    // OAuth binding is the effective source bound for OAuth traffic. Source-wide
    // protocol limits must not silently override that independent account config.
    let oauth:Option<(Option<i64>,Option<i64>)>=c.query_row("SELECT max_input_tokens,max_output_tokens FROM oauth_channel_bindings WHERE channel_id=?1",[channel.0],|r|Ok((r.get(0)?,r.get(1)?))).optional()?;
    let (mut input,mut output,mut input_source,mut output_source)=if let Some((a,b))=oauth {
        (a.filter(|v|*v>0),b.filter(|v|*v>0),Some("oauth_binding"),Some("oauth_binding"))
    }else{
        let caps=crate::protocol_config::load(c,channel.0)?;
        (caps.max_input_tokens,caps.max_output_tokens,Some("source_protocols"),Some("source_protocols"))
    };
    // A source context may be a narrower initial estimate when references are
    // missing. Execution limits are resolved separately by the gateway.
    let manual=crate::model_registry::context_override(c,channel,mapping)?.filter(|v|*v>0);
    let entries=db::catalog::routing_entries(c,channel,&[crate::model_registry::upstream(mapping)])?;
    let mapped=manual.or_else(||crate::capability_detector::mapped_context(&entries,mapping));
    if let Some(value)=mapped {
        if input.is_none_or(|old|value<old) {
            input=Some(value);input_source=Some(if manual.is_some(){"model_context_override"}else{"upstream_catalog"});
        }
    }
    let scoped = specifications.scoped.as_ref().filter(|spec| compatible_kind(&task_type, &spec.kind));
    let defaults = specifications.defaults.as_ref().filter(|spec| compatible_kind(&task_type, &spec.kind));
    if matches!(task_type.as_str(), "chat" | "embeddings" | "rerank" | "unknown") {
        let latest = db::billing::latest_token_reference(c, channel.0, &mapping.model)?;
        let saved_input = latest.map(|(input, _)| input).filter(|n| *n > 0);
        let saved_output = latest.map(|(_, output)| output)
            .filter(|n| *n > 0 || (*n == 0 && task_type == "unknown"));
        for (value, origin, explicit, saved, default) in [
            (&mut input, &mut input_source, scoped.and_then(|spec| spec.input_usage_reference),
                saved_input, defaults.and_then(|spec| spec.input_usage_reference)),
            (&mut output, &mut output_source, scoped.and_then(|spec| spec.output_usage_reference),
                saved_output, defaults.and_then(|spec| spec.output_usage_reference)),
        ] {
            if let Some((reference, source)) = usage_reference(explicit, saved, default) {
                *value = Some(reference);
                *origin = Some(source);
            }
        }
    }
    let mut quantity_usage_references = BTreeMap::new();
    let mut quantity_reference_sources = BTreeMap::new();
    if !allowed_units.is_empty() {
        let latest = db::billing::latest_quantity_reference(c, channel.0, &mapping.model)?;
        for &unit in &allowed_units {
            let saved = latest.as_ref().filter(|(saved_unit, _)| {
                saved_unit.as_str() == unit || (duration_unit(saved_unit) && duration_unit(unit))
            }).map(|(_, quantity)| *quantity);
            if let Some((quantity, origin)) = usage_reference(
                scoped.and_then(|spec| spec.quantity_reference(unit)),
                saved,
                defaults.and_then(|spec| spec.quantity_reference(unit)),
            ) {
                quantity_usage_references.insert(unit, quantity);
                quantity_reference_sources.insert(unit, origin);
            }
        }
    }
    // Fresh, same-source supplier declarations fill remaining missing values.
    let limits_discovery=super::model_limits::saved_discovery(c,channel.0,&mapping.model,crate::model_registry::upstream(mapping))?;
    if let Some(discovery)=limits_discovery.as_ref() {
        if input.is_none(){input=discovery["limits"]["max_input_tokens"].as_i64().filter(|v|*v>0);input_source=input.map(|_|"source_model_discovery");}
        if output.is_none(){output=discovery["limits"]["max_output_tokens"].as_i64().filter(|v|*v>0);output_source=output.map(|_|"source_model_discovery");}
    }
    if matches!(task_type.as_str(),"embeddings"|"rerank") {output=Some(0);output_source=Some("non_generation_model");}
    if input.is_none(){input_source=None;}if output.is_none(){output_source=None;}
    Ok(PricingOption{channel_id:channel.0,model:tokengo_shared::normalize_model_name(&mapping.model),upstream:crate::model_registry::upstream(mapping).into(),task_type,task_source,pricing_kind:pricing_kind.into(),allowed_pricing_kinds,recommended_unit,allowed_units,max_input_tokens:input,max_output_tokens:output,input_usage_reference:input,output_usage_reference:output,quantity_usage_references,quantity_reference_sources,max_audio_seconds:None,input_bound_source:input_source,output_bound_source:output_source,automatic_settlement,automatic_settlement_scope,automatic_settlement_scopes,image_upstream,limits_discovery})
}
pub(super) fn list(c:&Connection)->db::Result<Vec<PricingOption>> {
    let mut out=Vec::new();
    for channel in channels::list(c)? {
        let linked:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM source_credentials WHERE source_id=?1)",[channel.id.0],|r|r.get(0))?;
        let credential=db::provider_pool::source_credential(c,channel.id.0)?;
        if !channel.enabled||!channel.provider_enabled||(linked&&credential.as_ref().is_none_or(|v|!v.enabled)){continue;}
        for mapping in channel.models.iter().filter(|m|m.enabled) {
            if db::model_routes::is_auto(&mapping.model)||!db::model_routes::enabled(c,&mapping.model)? {continue;}
            out.push(for_mapping(c,&channel,mapping)?);
        }
    }
    Ok(out)
}
/// Legacy API callers may price an as-yet-unmapped name. Keep that compatibility,
/// but known model/source pairs always use their current configuration and type.
pub(super) fn for_pair(c:&Connection,channel:i64,model:&str)->db::Result<Option<PricingOption>> {
    if let Some(row)=channels::get(c,ChannelId(channel))? {
        let linked:bool=c.query_row("SELECT EXISTS(SELECT 1 FROM source_credentials WHERE source_id=?1)",[channel],|r|r.get(0))?;
        let credential=db::provider_pool::source_credential(c,channel)?;
        if !row.enabled||!row.provider_enabled||(linked&&credential.as_ref().is_none_or(|v|!v.enabled)) {
            return Err(db::DbError::Other("来源渠道或上游凭据已失效，请刷新模型配置。".into()));
        }
        if let Some(mapping)=row.models.iter().find(|m|same_model_name(&m.model,model)){
            if !mapping.enabled||!db::model_routes::enabled(c,model)? {return Err(db::DbError::Other("模型已停用，请刷新模型配置。".into()));}
            return for_mapping(c,&row,mapping).map(Some);
        }
    }
    Ok(None)
}
pub(super) fn require_kind(option:Option<&PricingOption>,kind:&str)->db::Result<()> {
    if option.is_some_and(|v|!v.allowed_pricing_kinds.contains(&kind)){return Err(db::DbError::Other("所选模型类型不适用此计价方式，请按模型类型重新选择。".into()));}Ok(())
}
