//! Auto strategies, persistent order.
use rusqlite::{Connection,params};
use serde::{Serialize,Deserialize};
use tokengo_shared::normalize_model_name as norm;
use super::{Result,settings,model_routes,scores};
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Policy { pub strategy:String,pub explore:bool }
impl Default for Policy {fn default()->Self{Self{strategy:"sequence".into(),explore:false}}}
pub fn get(c:&Connection)->Result<Policy>{Ok(settings::get(c,"auto_policy")?.and_then(|v|serde_json::from_str(&v).ok()).unwrap_or_default())}
pub fn save(c:&Connection,p:&Policy)->Result<()>{if !["sequence","balanced","fastest","stable","idle"].contains(&p.strategy.as_str()){return Err(super::DbError::Other("不支持的路由策略".into()));}settings::set(c,"auto_policy",&serde_json::to_string(p).unwrap())}
pub fn ordered(c:&Connection)->Result<Vec<String>>{
 let routes=model_routes::list(c)?;let mut names:Vec<_>=routes.into_iter().map(|r|r.name).collect();
 let saved:Vec<String>=settings::get(c,"auto_order")?.and_then(|s|serde_json::from_str(&s).ok()).unwrap_or_default();
 names.sort_by_key(|n|saved.iter().position(|s|norm(s)==norm(n)).unwrap_or(usize::MAX));Ok(names)
}
pub fn sync_order(c:&Connection)->Result<()>{let names=ordered(c)?;settings::set(c,"auto_order",&serde_json::to_string(&names).unwrap())}
pub fn move_model(c:&Connection,name:&str,up:bool)->Result<()>{let mut list=ordered(c)?;let Some(i)=list.iter().position(|n|norm(n)==norm(name)) else{return Err(super::DbError::Other("模型未勾选".into()));};let j=if up{i.saturating_sub(1)}else{(i+1).min(list.len()-1)};list.swap(i,j);settings::set(c,"auto_order",&serde_json::to_string(&list).unwrap())}
/// 批量保存模型排序：只保留当前已勾选的模型（去重并规范化名称），未出现在提交列表中的模型按原相对顺序追加在后。
pub fn save_order(c:&Connection,desired:&[String])->Result<Vec<String>>{
 let current=ordered(c)?;
 let mut merged=Vec::with_capacity(current.len());
 for raw in desired {
  let key=norm(raw);
  if key.is_empty(){continue;}
  if let Some(canonical)=current.iter().find(|n|norm(n)==key) {
   if !merged.iter().any(|existing:&String|norm(existing)==key) {
    merged.push(canonical.clone());
   }
  }
 }
 for existing in current {
  let key=norm(&existing);
  if !merged.iter().any(|n:&String|norm(n)==key) {
   merged.push(existing);
  }
 }
 settings::set(c,"auto_order",&serde_json::to_string(&merged).unwrap())?;
 Ok(merged)
}
/// Names are already capability-filtered; time and random inputs are injected for testing.
pub fn rank(c:&Connection,names:&mut Vec<String>,p:&Policy,seq:u64,draw:u64)->Result<Option<String>>{
 let order=ordered(c)?;names.sort_by_key(|n|order.iter().position(|x|norm(x)==norm(n)).unwrap_or(usize::MAX));
 let scoring=matches!(p.strategy.as_str(),"fastest"|"stable");
 // Sequence, balance and idle are metadata-only decisions. Do not couple every
 // normal request to the size (or availability) of the attempt history.
 let mut stats=if scoring {scores::all(c,super::now_ms())?}else{std::collections::HashMap::new()};
 match p.strategy.as_str(){
 "balanced"=>{if !names.is_empty(){let n=names.len();names.rotate_left(seq as usize%n);}},
 "fastest"=>names.sort_by_key(|n|{let s=stats.get(&norm(n));(s.map(|s|s.samples<5).unwrap_or(true),s.and_then(|s|s.avg_first_byte_ms.or(s.avg_ms)).unwrap_or(i64::MAX))}),
 "stable"=>names.sort_by(|a,b|{let confidence=|n:&String|stats.get(&norm(n)).map(|s|s.successes as f64/(s.samples+5) as f64).unwrap_or(-1.0);confidence(b).total_cmp(&confidence(a)).then_with(||stats.get(&norm(a)).and_then(|s|s.avg_ms).unwrap_or(i64::MAX).cmp(&stats.get(&norm(b)).and_then(|s|s.avg_ms).unwrap_or(i64::MAX)))}),_=>{}
 }
 let mut explored=None;
 if p.explore && draw%100<5 && names.len()>1 {
  // Lifetime attribution determines unused; a window expiry is not 'never used'.
  let unused:Vec<String>=names.iter().filter(|n|!c.query_row("SELECT EXISTS(SELECT 1 FROM attempts WHERE model_name=?1)",[n.as_str()],|r|r.get::<_,bool>(0)).unwrap_or(false)).cloned().collect();
  let pool=if unused.is_empty(){if !scoring {stats=scores::all(c,super::now_ms())?;}let mut low=names.clone();low.sort_by(|a,b|stats.get(&norm(a)).map(|s|s.value()).unwrap_or(-1.0).total_cmp(&stats.get(&norm(b)).map(|s|s.value()).unwrap_or(-1.0)));low.truncate((low.len()+1)/2);low}else{unused};
  if !pool.is_empty(){let pick=pool[(draw/100) as usize%pool.len()].clone();if let Some(i)=names.iter().position(|n|n==&pick){let n=names.remove(i);names.insert(0,n);explored=Some(pick);}}
 }
 Ok(explored)
}
#[derive(Debug,Clone,Serialize)]
pub struct Cooldown {pub channel_id:i64,pub model:String,pub upstream:String,pub failures:i64,pub until_ms:i64,pub reason:String,pub generation:i64,pub lease_until:i64}
pub fn rows(c:&Connection,name:&str)->Result<Vec<Cooldown>>{
 let mut st=c.prepare("SELECT channel_id,model_name,upstream_model,failures,until_ms,reason,generation,lease_until FROM model_cooldowns WHERE model_name=?1")?;
 let r=st.query_map([norm(name)],|r|Ok(Cooldown{channel_id:r.get(0)?,model:r.get(1)?,upstream:r.get(2)?,failures:r.get(3)?,until_ms:r.get(4)?,reason:r.get(5)?,generation:r.get(6)?,lease_until:r.get(7)?}))?.collect::<rusqlite::Result<_>>()?;Ok(r)
}
pub fn reset(c:&Connection,name:&str,id:Option<i64>)->Result<()>{c.execute("UPDATE model_cooldowns SET failures=0,until_ms=0,lease_until=0,reason='',generation=generation+1 WHERE model_name=?1 AND (?2 IS NULL OR channel_id=?2)",params![norm(name),id])?;Ok(())}
#[cfg(test)]mod ranking_tests {
 use super::*;
 fn fixture()->Connection{let c=crate::db::open_in_memory().unwrap();c.execute("INSERT INTO channels(name,base_url,enabled) VALUES('x','http://x',1)",[]).unwrap();for n in ["a","b","c"]{c.execute("INSERT INTO channel_models(channel_id,model_name) VALUES(1,?1)",[n]).unwrap();}c}
 #[test]fn sequence_is_persistent_and_balance_rotates(){let c=fixture();move_model(&c,"b",true).unwrap();let mut n=vec!["c".into(),"a".into(),"b".into()];rank(&c,&mut n,&Policy::default(),10,0).unwrap();assert_eq!(n,vec!["b","a","c"]);let p=Policy{strategy:"balanced".into(),explore:false};rank(&c,&mut n,&p,1,0).unwrap();assert_eq!(n,vec!["a","c","b"]);}
 #[test]fn save_order_deduplicates_filters_unknown_and_preserves_omitted(){let c=fixture();let saved=save_order(&c,&["C".into(),"unknown".into(),"c".into(),"a".into()]).unwrap();assert_eq!(saved,vec!["c","a","b"]);assert_eq!(ordered(&c).unwrap(),vec!["c","a","b"]);}
 #[test]
 fn non_scoring_strategies_do_not_read_attempt_history() {
  let c=fixture();
  // A missing history store exposes accidental work even with no samples. The
  // ordering metadata remains intact, so these strategies must still operate.
  c.execute_batch("DROP TABLE attempts;").unwrap();
  for strategy in ["sequence","balanced","idle"] {
   for (explore,draw) in [(false,0),(true,99)] {
    let mut names=vec!["b".into(),"a".into()];
    assert!(rank(&c,&mut names,&Policy{strategy:strategy.into(),explore},1,draw).unwrap().is_none());
    assert_eq!(names.len(),2);
   }
  }
  let mut names=vec!["a".into(),"b".into()];
  assert!(rank(&c,&mut names,&Policy{strategy:"fastest".into(),explore:false},0,99).is_err(),"scoring policies must still consult the actual history");
 }
 #[test]
 fn exploration_short_circuits_used_history_and_prefers_unused_model() {
  let c=fixture();
  c.execute_batch("INSERT INTO requests(id,ts_ms,endpoint,model,status) VALUES(1,0,'/v1/chat/completions','a','ok'); WITH RECURSIVE n(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM n WHERE i<20000) INSERT INTO attempts(request_id,ordinal,channel_id,outcome,model_name) SELECT 1,0,1,'success','a' FROM n;").unwrap();
  unsafe extern "C" fn stop(_: *mut std::ffi::c_void) -> std::ffi::c_int { 1 }
  unsafe { rusqlite::ffi::sqlite3_progress_handler(c.handle(),1000,Some(stop),std::ptr::null_mut()); }
  let mut names=vec!["a".into(),"b".into()];
  let result=rank(&c,&mut names,&Policy{strategy:"sequence".into(),explore:true},0,0);
  unsafe { rusqlite::ffi::sqlite3_progress_handler(c.handle(),0,None,std::ptr::null_mut()); }
  assert_eq!(result.unwrap(),Some("b".into()),"checking whether a model was ever used must stop at its first indexed match");
  assert_eq!(names[0],"b");
 }
 #[test]fn exploration_is_disabled_by_default_and_only_five_percent_of_draws(){let c=fixture();let mut count=0;for draw in 0..100{let mut n=vec!["a".into(),"b".into()];assert!(rank(&c,&mut n,&Policy::default(),0,draw).unwrap().is_none());let mut p=Policy::default();p.explore=true;if rank(&c,&mut n,&p,0,draw).unwrap().is_some(){count+=1;}}assert_eq!(count,5);}
}
