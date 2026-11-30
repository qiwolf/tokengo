//! Safe user-facing parameters share permissions across browser and key catalogs.
use axum::{body::{Body,to_bytes},http::{Request,StatusCode}};
use serde_json::{json,Value};
use tokengo_server::{app,db,AppState,Config,SharedState};
use tower::ServiceExt;

struct Fixture { state:SharedState, admin:String, dir:std::path::PathBuf }
impl Drop for Fixture {fn drop(&mut self){std::fs::remove_dir_all(&self.dir).ok();}}
impl Fixture {
 fn new()->Self {
  let dir=std::env::temp_dir().join(format!("model-parameters-{}",uuid::Uuid::new_v4()));std::fs::create_dir_all(&dir).unwrap();
  let state=AppState::init(Config{db_path:dir.join("db"),master_key_path:dir.join("key").to_string_lossy().into_owned(),..Default::default()}).unwrap();
  db::sessions::set_panel_password(&state.conn(),"fixture-panel-password").unwrap();let admin=db::sessions::create_session(&state.conn(),None).unwrap();Self{state,admin,dir}
 }
 fn channel(&self,url:&str,model:&str,upstream:&str)->i64 {
  let c=self.state.conn();let id=db::channels::create(&c,&db::channels::NewChannel{name:"private-source-label".into(),base_url:url.into(),enabled:true,unwrap_envelope:false,max_concurrent:0}).unwrap();
  db::channels::set_models(&c,id,&[db::channels::ModelMapping::new(model,Some(upstream.into()),false)]).unwrap();id.0
 }
 async fn call(&self,method:&str,path:&str,bearer:Option<&str>,cookie:Option<&str>,body:Option<Value>)->(StatusCode,Value,Option<String>){
  let mut b=Request::builder().method(method).uri(path).header("host","localhost").header("origin","http://localhost").header("x-tokengo-panel","1");
  if let Some(key)=bearer{b=b.header("authorization",format!("Bearer {key}"));}if let Some(cookie)=cookie{b=b.header("cookie",cookie);}
  let body=if let Some(body)=body{b=b.header("content-type","application/json");Body::from(body.to_string())}else{Body::empty()};
  let response=app(self.state.clone()).oneshot(b.body(body).unwrap()).await.unwrap();let status=response.status();let cookie=response.headers().get("set-cookie").map(|v|v.to_str().unwrap().split(';').next().unwrap().to_string());let bytes=to_bytes(response.into_body(),1<<20).await.unwrap();(status,serde_json::from_slice(&bytes).unwrap(),cookie)
 }
 async fn user(&self)->(i64,String){
  let(s,v,_)=self.call("POST","/api/managed-users",Some(&self.admin),None,Some(json!({"username":"parameter-user","display_name":"Parameter User","password":"parameter-fixture-password","policy":{"allowed_models":["public-alias","unknown"]}}))).await;assert_eq!(s,StatusCode::OK,"{v}");let id=v["user"]["id"].as_i64().unwrap();
  let(s,v,cookie)=self.call("POST","/api/account/login",None,None,Some(json!({"username":"parameter-user","password":"parameter-fixture-password"}))).await;assert_eq!(s,StatusCode::OK,"{v}");(id,cookie.unwrap())
 }
 fn key(&self,user:i64,channels:Option<Vec<i64>>)->String {db::identity::create_key(&self.state.conn(),user,"metadata fixture",&db::identity::Policy{allowed_channels:channels,..Default::default()},None,None).unwrap().1}
}
fn row<'a>(data:&'a Value,id:&str)->&'a Value{data.as_array().unwrap().iter().find(|v|v["id"]==id).unwrap()}
fn assert_safe(parameters:&Value){let text=parameters.to_string();for secret in ["private-source-label","source.invalid","token-plan.maas","upstream-secret","credential_id","channel_id","headers","nonce","cipher"]{assert!(!text.contains(secret),"public metadata leaked {secret}: {text}");}}

#[tokio::test]
async fn user_model_parameters_match_browser_and_key_metadata_without_exposing_sources(){
 let f=Fixture::new();let source=f.channel("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1","public-alias","qwen4-max");f.channel("https://source.invalid/v1","private-model","upstream-secret");
 let(user,cookie)=f.user().await;let key=f.key(user,Some(vec![source]));
 let(s,public,_)=f.call("GET","/v1/models",Some(&key),None,None).await;assert_eq!(s,StatusCode::OK,"{public}");let parameters=&row(&public["data"],"public-alias")["model_parameters"];
 assert_eq!(parameters["context_window"],1_000_000);assert_eq!(parameters["max_input_tokens"]["thinking_on"],983616);assert_eq!(parameters["max_input_tokens"]["thinking_off"],991808);
 assert_eq!(parameters["output_limits"]["max_tokens"]["thinking_on"],262144);assert_eq!(parameters["output_limits"]["max_tokens"]["semantics"],"total_output");assert_eq!(parameters["reasoning"]["levels"],json!(["none","low","high","xhigh"]));assert_eq!(parameters["evidence"]["live_capacity_verified"],false);assert_safe(parameters);
 let(s,own,_)=f.call("GET","/api/account/keys",None,Some(&cookie),None).await;assert_eq!(s,StatusCode::OK,"{own}");assert_eq!(own["models"],json!(["public-alias"]));assert_eq!(row(&own["model_metadata"],"public-alias")["model_parameters"],*parameters);assert!(!own["model_metadata"].to_string().contains("private-model"));
 assert_eq!(f.call("GET","/v1/models",None,None,None).await.0,StatusCode::UNAUTHORIZED);
 assert_eq!(f.call("GET","/api/account/keys",None,None,None).await.0,StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn user_model_parameters_aggregate_only_authorized_candidates_and_do_not_invent_caps(){
 let f=Fixture::new();let first=f.channel("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1","public-alias","qwen4-max");f.channel("https://maas.qianwenaiapi.com/compatible-mode/v1","public-alias","qwen3.8-max");f.channel("https://source.invalid/v1","unknown","upstream-secret");
 let(user,cookie)=f.user().await;let key=f.key(user,Some(vec![first]));
 let(_,public,_)=f.call("GET","/v1/models",Some(&key),None,None).await;let params=&row(&public["data"],"public-alias")["model_parameters"];assert_eq!(params["output_limits"]["max_tokens"]["semantics"],"total_output");
 let(_,own,_)=f.call("GET","/api/account/keys",None,Some(&cookie),None).await;let mixed=&row(&own["model_metadata"],"public-alias")["model_parameters"];
 assert_eq!(mixed["context_window"],1_000_000);assert!(mixed["output_limits"]["max_tokens"]["semantics"].is_null(),"different total vs answer-only caps must remain unknown");assert!(mixed["output_limits"]["max_tokens"]["thinking_on"].is_null());assert_eq!(mixed["reasoning"]["levels"],json!(["none","low","xhigh"]));assert_safe(mixed);
 assert!(mixed["constraints"].as_array().unwrap().iter().any(|value|value.as_str().is_some_and(|text|text.contains("enable_thinking=false"))),"a source-specific safety constraint must survive multi-source aggregation");
 let unknown=&row(&own["model_metadata"],"unknown")["model_parameters"];assert!(unknown["context_window"].is_null());assert!(unknown["output_limits"]["max_tokens"]["thinking_on"].is_null());assert_eq!(unknown["reasoning"]["levels"],json!([]));assert_safe(unknown);
}

#[tokio::test]
async fn user_model_parameters_do_not_promote_price_references_or_assumed_model_names(){
 let f=Fixture::new();let source=f.channel("https://source.invalid/v1","public-alias","upstream-secret");let(user,cookie)=f.user().await;
 {let c=f.state.conn();c.execute("INSERT INTO model_specifications(model_id,provider_id,source_url,specification) VALUES('upstream-secret',NULL,NULL,?1)",[json!({"kind":"chat","context_window":64000,"input_usage_reference":32000,"output_usage_reference":8000,"origin":"maintained"}).to_string()]).unwrap();}
 let key=f.key(user,Some(vec![source]));let(_,public,_)=f.call("GET","/v1/models",Some(&key),None,None).await;let m=row(&public["data"],"public-alias");assert_eq!(m["specifications"]["output_usage_reference"],8000);let p=&m["model_parameters"];assert_eq!(p["context_window"],64000);assert!(p["max_input_tokens"]["thinking_on"].is_null());assert!(p["output_limits"]["max_tokens"]["thinking_on"].is_null());assert_safe(p);
 let(_,own,_)=f.call("GET","/api/account/keys",None,Some(&cookie),None).await;assert_eq!(row(&own["model_metadata"],"public-alias")["model_parameters"],*p);
}

#[tokio::test]
async fn user_model_parameters_keep_declared_context_provenance_and_documented_input_ceiling(){
 let f=Fixture::new();let source=f.channel("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1","public-alias","qwen4-max");
 {let c=f.state.conn();let caps=tokengo_server::protocol_config::Capabilities{max_input_tokens:Some(2_000_000),max_output_tokens:Some(600_000),..Default::default()};tokengo_server::protocol_config::save(&c,source,&caps).unwrap();
  db::catalog::replace(&c,tokengo_shared::ChannelId(source),&tokengo_server::upstream::parse_model_catalog(r#"{"data":[{"id":"qwen4-max","context_length":32000}]}"#),db::now_ms()).unwrap();}
 let(user,_)=f.user().await;let key=f.key(user,Some(vec![source]));let(_,public,_)=f.call("GET","/v1/models",Some(&key),None,None).await;let p=&row(&public["data"],"public-alias")["model_parameters"];
 assert_eq!(p["context_window"],32000);assert_eq!(p["evidence"]["source"],"multiple_sources");assert_eq!(p["context_evidence"]["source"],"source_declared");
 assert_eq!(p["max_input_tokens"]["thinking_on"],32000);assert_eq!(p["max_input_tokens"]["thinking_off"],32000);assert_safe(p);
 {let c=f.state.conn();db::catalog::replace(&c,tokengo_shared::ChannelId(source),&[],db::now_ms()).unwrap();}
 let(_,without_claim,_)=f.call("GET","/v1/models",Some(&key),None,None).await;let unclaimed=&row(&without_claim["data"],"public-alias")["model_parameters"];
 assert_eq!(unclaimed["context_window"],1_000_000);assert_eq!(unclaimed["max_input_tokens"]["thinking_on"],983616);assert_eq!(unclaimed["max_input_tokens"]["thinking_off"],991808,"the oversized local input setting cannot expand the documented API maximum even without a narrow source window");
}

#[tokio::test]
async fn user_model_parameters_expose_explicit_generic_max_input_without_promoting_references(){
 let f=Fixture::new();let source=f.channel("https://source.invalid/v1","public-alias","upstream-secret");let(user,_)=f.user().await;
 {let c=f.state.conn();c.execute("INSERT INTO model_specifications(model_id,provider_id,source_url,specification) VALUES('upstream-secret',NULL,NULL,?1)",[json!({"kind":"chat","context_window":64000,"max_input_tokens":50000,"input_usage_reference":32000,"output_usage_reference":8000,"origin":"maintained"}).to_string()]).unwrap();}
 let key=f.key(user,Some(vec![source]));let(_,public,_)=f.call("GET","/v1/models",Some(&key),None,None).await;let p=&row(&public["data"],"public-alias")["model_parameters"];
 assert_eq!(p["max_input_tokens"]["thinking_on"],50000);assert_eq!(p["max_input_tokens"]["thinking_off"],50000);assert!(p["output_limits"]["max_tokens"]["thinking_on"].is_null());assert_safe(p);
}

#[tokio::test]
async fn administrator_model_list_exposes_the_same_parameters_without_opening_management_to_users(){
 let f=Fixture::new();let source=f.channel("https://token-plan.maas.qianwenaiapi.com/compatible-mode/v1","public-alias","qwen4-max");let(user,cookie)=f.user().await;let key=f.key(user,Some(vec![source]));
 let(s,admin,_)=f.call("GET","/api/model-routes",Some(&f.admin),None,None).await;assert_eq!(s,StatusCode::OK,"{admin}");
 let route=admin["models"].as_array().unwrap().iter().find(|m|m["name"]=="public-alias").unwrap();assert_eq!(route["model_parameters"]["context_window"],1_000_000);assert_eq!(route["model_parameters"]["output_limits"]["max_tokens"]["thinking_on"],262144);
 let(_,client,_)=f.call("GET","/v1/models",Some(&key),None,None).await;assert_eq!(route["model_parameters"],row(&client["data"],"public-alias")["model_parameters"]);
 assert_eq!(f.call("GET","/api/model-routes",None,Some(&cookie),None).await.0,StatusCode::FORBIDDEN);
 assert_eq!(f.call("GET","/api/model-routes",None,None,None).await.0,StatusCode::UNAUTHORIZED);
}
