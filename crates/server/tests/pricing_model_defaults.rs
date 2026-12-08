//! Price configuration inherits current model parameters without editing those parameters.
use axum::{body::{Body,to_bytes},http::{Request,StatusCode}};
use serde_json::{json,Value};
use tokengo_server::{app,db,AppState,Config,SharedState};
use tower::ServiceExt;

struct Fixture{state:SharedState,admin:String,channel:i64,dir:std::path::PathBuf}
impl Drop for Fixture{fn drop(&mut self){let _=std::fs::remove_dir_all(&self.dir);}}
impl Fixture {
    fn new()->Self{
        let dir=std::env::temp_dir().join(format!("tokengo-model-price-{}",uuid::Uuid::new_v4()));std::fs::create_dir_all(&dir).unwrap();
        let state=AppState::init(Config{db_path:dir.join("db"),master_key_path:dir.join("master").to_string_lossy().into_owned(),..Default::default()}).unwrap();
        let (admin,channel)={let c=state.conn();let admin=db::sessions::create_session(&c,None).unwrap();let channel=db::channels::create(&c,&db::channels::NewChannel{name:"price source".into(),base_url:"https://fixture.invalid/v1".into(),enabled:true,unwrap_envelope:false,max_concurrent:0}).unwrap();
            let names=[("chat","physical-chat"),("embed","physical-embed"),("rank","physical-rank"),("voice","Qwen/Qwen3-ASR-1.7B"),("speak","physical-tts"),("picture","physical-image"),("movie","physical-video"),("tool","physical-tool"),("unrecorded","physical-unrecorded"),("audio","physical-audio")];
            db::channels::set_models(&c,channel,&names.iter().map(|(name,upstream)|db::channels::ModelMapping::new(*name,Some((*upstream).into()),false)).collect::<Vec<_>>()).unwrap();
            for (name,kind) in [("chat",tokengo_shared::ModelKind::Chat),("embed",tokengo_shared::ModelKind::Embeddings),("rank",tokengo_shared::ModelKind::Rerank),("voice",tokengo_shared::ModelKind::Audio),("speak",tokengo_shared::ModelKind::Audio),("picture",tokengo_shared::ModelKind::Image),("movie",tokengo_shared::ModelKind::Video),("audio",tokengo_shared::ModelKind::Audio)]{db::kinds::set(&c,name,kind).unwrap();}
            db::model_access::set_catalog_purpose(&c,"tool","tools").unwrap();
            c.execute("INSERT INTO channel_catalog(channel_id,model_id,kind_claim,context_window) VALUES(?1,'physical-tts','tts',NULL)",[channel.0]).unwrap();
            (admin,channel.0)};
        Self{state,admin,channel,dir}
    }
    async fn call(&self,path:&str,body:Option<Value>,admin:bool)->(StatusCode,Value){
        let mut request=Request::builder().uri(path).method(if body.is_some(){"POST"}else{"GET"}).header("content-type","application/json");if admin{request=request.header("authorization",format!("Bearer {}",self.admin));}
        let response=app(self.state.clone()).oneshot(request.body(body.map(|v|Body::from(v.to_string())).unwrap_or_else(Body::empty)).unwrap()).await.unwrap();let status=response.status();let bytes=to_bytes(response.into_body(),2<<20).await.unwrap();(status,serde_json::from_slice(&bytes).unwrap())
    }
    fn configure_bounds(&self,input:i64,output:i64){tokengo_server::protocol_config::save(&self.state.conn(),self.channel,&tokengo_server::protocol_config::Capabilities{max_input_tokens:Some(input),max_output_tokens:Some(output),..Default::default()}).unwrap();}
    fn price(&self,model:&str)->Value{json!({"channel_id":self.channel,"model":model,"input_micro_per_million":1000000,"output_micro_per_million":2000000})}
}
#[tokio::test]
async fn model_pricing_metadata_is_admin_only_type_aware_and_source_bound(){
    let f=Fixture::new();f.configure_bounds(128000,32000);
    assert_eq!(f.call("/api/pricing/options",None,false).await.0,StatusCode::UNAUTHORIZED);
    let (_,secret)=db::identity::create_key(&f.state.conn(),1,"metadata forbidden",&Default::default(),None,None).unwrap();
    let response=app(f.state.clone()).oneshot(Request::builder().uri("/api/pricing/options").header("authorization",format!("Bearer {secret}")).body(Body::empty()).unwrap()).await.unwrap();assert_eq!(response.status(),StatusCode::FORBIDDEN);
    let(status,v)=f.call("/api/pricing/options",None,true).await;assert_eq!(status,StatusCode::OK,"{v}");let rows=v["options"].as_array().unwrap();let get=|name:&str|rows.iter().find(|r|r["model"]==name).unwrap();
    assert_eq!(get("chat")["max_input_tokens"],128000);assert_eq!(get("chat")["max_output_tokens"],32000);assert_eq!(get("chat")["input_bound_source"],"source_protocols");
    for name in ["embed","rank"]{assert_eq!(get(name)["pricing_kind"],"token");assert_eq!(get(name)["max_output_tokens"],0);}
    assert_eq!(get("voice")["task_type"],"asr");assert_eq!(get("voice")["task_source"],"model_identifier");assert_eq!(get("voice")["allowed_units"],json!(["second","minute","hour"]));assert_eq!(get("voice")["automatic_settlement"],true);assert!(get("voice")["max_audio_seconds"].is_null());
    assert_eq!(get("speak")["task_type"],"tts");assert_eq!(get("speak")["task_source"],"upstream_catalog");assert!(get("speak")["recommended_unit"].is_null());assert_eq!(get("speak")["allowed_units"],json!(["character","byte"]));assert_eq!(get("speak")["automatic_settlement"],false);
    assert_eq!(get("picture")["pricing_kind"],"unit");assert_eq!(get("picture")["recommended_unit"],"image");assert_eq!(get("picture")["automatic_settlement"],false);
    assert_eq!(get("movie")["pricing_kind"],"unit");assert!(get("movie")["recommended_unit"].is_null());assert_eq!(get("movie")["allowed_units"],json!(["video","second","minute","hour"]));assert_eq!(get("movie")["automatic_settlement"],false);
    assert_eq!(get("tool")["pricing_kind"],"request");assert_eq!(get("unrecorded")["pricing_kind"],"unknown");assert_eq!(get("audio")["task_type"],"audio");assert!(get("audio")["recommended_unit"].is_null());
    assert!(!v.to_string().contains(&secret));
    db::model_routes::set_enabled(&f.state.conn(),"chat",false).unwrap();let(_,v)=f.call("/api/pricing/options",None,true).await;assert!(v["options"].as_array().unwrap().iter().all(|r|r["model"]!="chat"));
}
#[tokio::test]
async fn rate_only_updates_keep_saved_references_when_protocol_limits_change(){
    let f=Fixture::new();
    let(status,_)=f.call("/api/pricing",Some(f.price("chat")),true).await;assert_eq!(status,StatusCode::BAD_REQUEST);
    let mut manual=f.price("chat");manual["max_input_tokens"]=json!(1000);manual["max_output_tokens"]=json!(2000);let(status,v)=f.call("/api/pricing",Some(manual.clone()),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],1000);
    f.configure_bounds(128000,32000);
    let raw_before=db::settings::get(&f.state.conn(),&format!("channel_protocols:{}",f.channel)).unwrap();
    let(status,v)=f.call("/api/pricing",Some(f.price("chat")),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],1000);assert_eq!(v["price"]["max_output_tokens"],2000);
    // Administrators may adjust prefilled price bounds without rewriting the
    // source protocol parameters. Omitted fields carry forward the latest saved reference.
    let(status,v)=f.call("/api/pricing",Some(manual),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],1000);assert_eq!(v["price"]["max_output_tokens"],2000);assert_eq!(raw_before,db::settings::get(&f.state.conn(),&format!("channel_protocols:{}",f.channel)).unwrap());
    f.configure_bounds(256000,64000);let(status,v)=f.call("/api/pricing",Some(f.price("chat")),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],1000);assert_eq!(v["price"]["max_output_tokens"],2000);
    for name in ["voice","speak","picture","movie","tool","audio"]{let(status,_)=f.call("/api/pricing",Some(f.price(name)),true).await;assert_eq!(status,StatusCode::BAD_REQUEST,"{name}");}
}
#[tokio::test]
async fn source_model_context_and_oauth_bounds_are_not_replaced_by_another_model_or_nominal_registry(){
    let f=Fixture::new();
    {let c=f.state.conn();c.execute("INSERT INTO channel_context_overrides(channel_id,upstream_model,context_window) VALUES(?1,'physical-chat',8192)",[f.channel]).unwrap();c.execute("INSERT INTO channel_catalog(channel_id,model_id,context_window) VALUES(?1,'physical-embed',4096)",[f.channel]).unwrap();}
    let(_,v)=f.call("/api/pricing/options",None,true).await;let rows=v["options"].as_array().unwrap();let chat=rows.iter().find(|r|r["model"]=="chat").unwrap();assert_eq!(chat["max_input_tokens"],8192);assert!(chat["max_output_tokens"].is_null());let embed=rows.iter().find(|r|r["model"]=="embed").unwrap();assert_eq!(embed["max_input_tokens"],4096);assert_eq!(embed["max_output_tokens"],0);let rank=rows.iter().find(|r|r["model"]=="rank").unwrap();assert!(rank["max_input_tokens"].is_null());
    let mut body=f.price("chat");body["max_output_tokens"]=json!(1024);let(status,v)=f.call("/api/pricing",Some(body),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],8192);
    f.configure_bounds(128000,32000);let(_,v)=f.call("/api/pricing/options",None,true).await;assert_eq!(v["options"].as_array().unwrap().iter().find(|r|r["model"]=="chat").unwrap()["max_input_tokens"],8192);
    {let c=f.state.conn();c.execute("INSERT INTO oauth_accounts(label,issuer,subject,client_id,status,scopes_json,expires_at,earliest_refresh_at) VALUES('synthetic','https://auth.openai.com','synthetic','synthetic','active','[]',?1,0)",[db::now_ms()+60000]).unwrap();let account=c.last_insert_rowid();c.execute("INSERT INTO oauth_channel_bindings(channel_id,account_id,max_input_tokens,max_output_tokens) VALUES(?1,?2,4096,2048)",rusqlite::params![f.channel,account]).unwrap();}
    let(_,v)=f.call("/api/pricing/options",None,true).await;let chat=v["options"].as_array().unwrap().iter().find(|r|r["model"]=="chat").unwrap();assert_eq!(chat["input_usage_reference"],8192);assert_eq!(chat["output_usage_reference"],1024);assert_eq!(chat["input_bound_source"],"existing_price");
}
#[tokio::test]
async fn units_follow_model_type_and_cannot_create_accidental_token_prices(){
    let f=Fixture::new();
    for(name,unit,valid)in[("voice","minute",true),("voice","character",false),("speak","character",true),("speak","second",false),("picture","image",true),("movie","video",true),("movie","second",true),("movie","minute",true),("movie","hour",true),("movie","character",false),("chat","second",false)]{
        let body=json!({"channel_id":f.channel,"model":name,"unit":unit,"micro_per_unit":120000,"max_quantity_milli":60000});let(status,v)=f.call("/api/unit-pricing",Some(body),true).await;assert_eq!(status,if valid{StatusCode::OK}else{StatusCode::BAD_REQUEST},"{name}/{unit}: {v}");
    }
    let(status,_)=f.call("/api/request-pricing",Some(json!({"channel_id":f.channel,"model":"voice","micro_per_call":1})),true).await;assert_eq!(status,StatusCode::BAD_REQUEST);
    let(status,v)=f.call("/api/request-pricing",Some(json!({"channel_id":f.channel,"model":"tool","micro_per_call":1})),true).await;assert_eq!(status,StatusCode::OK,"{v}");
}

#[tokio::test]
async fn price_mutation_rechecks_source_and_model_activity_without_touching_old_versions(){
    let f=Fixture::new();f.configure_bounds(8192,2048);
    let(status,v)=f.call("/api/pricing",Some(f.price("chat")),true).await;assert_eq!(status,StatusCode::OK,"{v}");let original=v["price"].clone();
    db::model_routes::set_enabled(&f.state.conn(),"chat",false).unwrap();let(status,_)=f.call("/api/pricing",Some(f.price("chat")),true).await;assert_eq!(status,StatusCode::BAD_REQUEST);
    db::model_routes::set_enabled(&f.state.conn(),"chat",true).unwrap();db::channels::set_enabled(&f.state.conn(),tokengo_shared::ChannelId(f.channel),false).unwrap();let(status,_)=f.call("/api/pricing",Some(f.price("chat")),true).await;assert_eq!(status,StatusCode::BAD_REQUEST);
    let prices=db::billing::list_prices(&f.state.conn()).unwrap();assert_eq!(prices.len(),1);
    // API lifecycle metadata is separate from the immutable financial price.
    // Compare every persisted price field, then check the lifecycle independently.
    let mut original_price=original.clone();
    for field in ["enabled","deleted","is_latest","effective"] {original_price.as_object_mut().unwrap().remove(field);}
    assert_eq!(serde_json::to_value(&prices[0]).unwrap(),original_price);
    assert_eq!(original["enabled"],true);assert_eq!(original["deleted"],false);
    assert_eq!(original["is_latest"],true);assert_eq!(original["effective"],true);
    let current=db::billing::enrich_price(&f.state.conn(),"token",serde_json::to_value(&prices[0]).unwrap()).unwrap();
    for field in ["enabled","deleted","is_latest","effective"] {assert_eq!(current[field],original[field],"source/model activation must not rewrite price lifecycle: {field}");}
}

#[tokio::test]
async fn explicit_audio_purpose_overrides_old_chat_kind_for_pricing_without_changing_routing(){
    let f=Fixture::new();f.configure_bounds(8192,2048);
    {let c=f.state.conn();db::kinds::set(&c,"voice",tokengo_shared::ModelKind::Chat).unwrap();db::model_access::set_catalog_purpose(&c,"voice","audio").unwrap();}
    let(status,v)=f.call("/api/pricing/options",None,true).await;assert_eq!(status,StatusCode::OK,"{v}");let voice=v["options"].as_array().unwrap().iter().find(|r|r["model"]=="voice").unwrap();assert_eq!(voice["task_type"],"asr");assert_eq!(voice["pricing_kind"],"unit");assert_eq!(voice["allowed_units"],json!(["second","minute","hour"]));
    let(status,_)=f.call("/api/pricing",Some(f.price("voice")),true).await;assert_eq!(status,StatusCode::BAD_REQUEST);
    let(status,v)=f.call("/api/unit-pricing",Some(json!({"channel_id":f.channel,"model":"voice","unit":"minute","micro_per_unit":120000,"max_quantity_milli":60000})),true).await;assert_eq!(status,StatusCode::OK,"{v}");
    let c=f.state.conn();assert_eq!(db::kinds::get(&c,"voice").unwrap().unwrap().kind,tokengo_shared::ModelKind::Chat);assert_eq!(db::model_access::catalog_purpose(&c,"voice").unwrap(),"audio");assert!(db::billing::list_prices(&c).unwrap().is_empty());
}

#[tokio::test]
async fn explicit_price_bounds_remain_editable_and_invalid_explicit_values_never_fall_back(){
 let f=Fixture::new();f.configure_bounds(128000,32000);
 let original=db::settings::get(&f.state.conn(),&format!("channel_protocols:{}",f.channel)).unwrap();
 let mut body=f.price("chat");body["max_input_tokens"]=json!(256000);body["max_output_tokens"]=json!(64000);
 let(status,v)=f.call("/api/pricing",Some(body.clone()),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],256000);assert_eq!(v["price"]["max_output_tokens"],64000);
 let old_id=v["price"]["id"].as_i64().unwrap();body["max_input_tokens"]=json!(64000);body["max_output_tokens"]=json!(16000);
 let response=app(f.state.clone()).oneshot(Request::builder().method("PUT").uri(format!("/api/pricing/{old_id}")).header("authorization",format!("Bearer {}",f.admin)).header("content-type","application/json").body(Body::from(body.to_string())).unwrap()).await.unwrap();assert_eq!(response.status(),StatusCode::OK);let raw=to_bytes(response.into_body(),1<<20).await.unwrap();let v:Value=serde_json::from_slice(&raw).unwrap();assert_eq!(v["price"]["max_input_tokens"],64000);assert_eq!(v["price"]["max_output_tokens"],16000);
 for field in ["max_input_tokens","max_output_tokens"] {for value in [json!(-1),json!(0),Value::Null,json!("1024"),json!(1.5)] {let mut body=f.price("chat");body[field]=value.clone();let(status,v)=f.call("/api/pricing",Some(body),true).await;assert_eq!(status,StatusCode::BAD_REQUEST,"{field}={value} must not silently use auto metadata: {v}");}}
 for model in ["embed","rank"] {let mut body=f.price(model);body["max_input_tokens"]=json!(4096);body["max_output_tokens"]=json!(0);let(status,v)=f.call("/api/pricing",Some(body.clone()),true).await;assert_eq!(status,StatusCode::OK,"{v}");assert_eq!(v["price"]["max_input_tokens"],4096);assert_eq!(v["price"]["max_output_tokens"],0);body["max_output_tokens"]=json!(64);assert_eq!(f.call("/api/pricing",Some(body),true).await.0,StatusCode::BAD_REQUEST);}
 assert_eq!(original,db::settings::get(&f.state.conn(),&format!("channel_protocols:{}",f.channel)).unwrap());
}

#[tokio::test]
async fn qwen_image_settlement_metadata_matches_only_the_supported_source_and_model() {
    let f = Fixture::new();
    let qwen_channel = {
        let c = f.state.conn();
        let pro = "qwen-image-3.0-pro";
        let standard = "qwen-image-3.0";
        for model in [pro, standard] {
            db::kinds::set(&c, model, tokengo_shared::ModelKind::Image).unwrap();
        }
        let channel = db::channels::create(&c, &db::channels::NewChannel {
            name: "Qwen Token Plan fixture".into(),
            base_url: "https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1".into(),
            enabled: true,
            unwrap_envelope: false,
            max_concurrent: 0,
        }).unwrap();
        for id in [channel, tokengo_shared::ChannelId(f.channel)] {
            db::channels::set_secret(&c, &f.state.secrets, id, "fixture-secret").unwrap();
            db::channels::set_models(&c, id, &[
                db::channels::ModelMapping::new(pro, Some(pro.into()), false),
                db::channels::ModelMapping::new(standard, Some(standard.into()), false),
            ]).unwrap();
        }
        db::provider_pool::backfill(&c, &f.state.secrets).unwrap();
        assert!(db::provider_pool::source_credential(&c, channel.0).unwrap().unwrap().enabled);
        channel.0
    };
    let (status, value) = f.call("/api/pricing/options", None, true).await;
    assert_eq!(status, StatusCode::OK, "{value}");
    let options = value["options"].as_array().unwrap();
    for (channel, upstream, expected) in [
        (qwen_channel, "qwen-image-3.0-pro", true),
        (qwen_channel, "qwen-image-3.0", false),
        (f.channel, "qwen-image-3.0-pro", false),
    ] {
        let row = options.iter().find(|row| row["channel_id"] == channel && row["upstream"] == upstream).unwrap();
        assert_eq!(row["automatic_settlement"], expected, "{row}");
        if expected {
            assert_eq!(row["automatic_settlement_scope"], json!({
                "endpoint": "/v1/images/generations",
                "mode": "text_to_image",
                "size": "1024x1024",
                "max_images": 1
            }));
        } else {
            assert!(row.get("automatic_settlement_scope").is_none(), "{row}");
        }
    }
}
