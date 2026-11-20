//! Active image-input verification, isolated from user traffic and routing state.
use std::{hash::{Hash,Hasher},time::Duration};
use crate::{SharedState,db::{self,channels,model_routes,now_ms},gateway::EndpointKind};
use rusqlite::OptionalExtension;
use tokengo_shared::ModelKind;

// v32 persisted fingerprints hash the Debug bytes of ChannelRow/ModelMapping.
// Keep that exact projection: grouping and the new mapping switch are not source
// identity. Eligibility is still checked by channels_for/provider_enabled.
struct V32Mapping<'a>(&'a channels::ModelMapping);
impl std::fmt::Debug for V32Mapping<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ModelMapping")
            .field("model", &self.0.model)
            .field("upstream", &self.0.upstream)
            .field("vision", &self.0.vision)
            .field("drop_fields", &self.0.drop_fields)
            .finish()
    }
}
struct V32Channel<'a>(&'a channels::ChannelRow);
impl std::fmt::Debug for V32Channel<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let row = self.0;
        let models: Vec<_> = row.models.iter().map(V32Mapping).collect();
        f.debug_struct("ChannelRow")
            .field("id", &row.id)
            .field("name", &row.name)
            .field("base_url", &row.base_url)
            .field("enabled", &row.enabled)
            .field("has_secret", &row.has_secret)
            .field("unwrap_envelope", &row.unwrap_envelope)
            .field("max_concurrent", &row.max_concurrent)
            .field("priority", &row.priority)
            .field("headers", &row.headers)
            .field("models", &models)
            .finish()
    }
}
fn fingerprint(row: &channels::ChannelRow) -> String {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    format!("{:?}", V32Channel(row)).hash(&mut h);
    h.finish().to_string()
}
fn wire_fingerprint(row: &channels::ChannelRow, endpoint: EndpointKind) -> String {
    let previous = fingerprint(row);
    if endpoint == EndpointKind::Chat {
        // Preserve the existing backoff for channels whose native test is still Chat.
        previous
    } else {
        format!("vision-v2:{}:{previous}", endpoint.path())
    }
}

pub fn spawn(state: SharedState) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut timer = tokio::time::interval(Duration::from_secs(5));
        timer.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            timer.tick().await;
            if let Err(error) = tick(&state).await {
                tracing::warn!("自动测视觉失败：{error}");
            }
        }
    })
}

fn still_eligible(
    conn: &rusqlite::Connection,
    id: tokengo_shared::ChannelId,
    name: &str,
    mapping_name: &str,
    endpoint: EndpointKind,
    expected: &str,
) -> db::Result<bool> {
    let Some(row) = channels::get(conn, id)? else { return Ok(false) };
    Ok(db::route_policy::load(conn, name)?.probe_enabled != Some(false)
        && crate::protocol_config::background_probe_allowed(conn, id.0)?
        && !db::provider_pool::source_credential(conn, id.0)?.is_some_and(|key| !key.enabled)
        && !channels::vision_manually_disabled(conn, id, mapping_name)?
        && !db::faults::has_fault(conn, id.0, Some(name))?
        && crate::protocol_config::probe_endpoint(conn, id.0, EndpointKind::Responses)? == endpoint
        && wire_fingerprint(&row, endpoint) == expected
        && model_routes::routes_for(conn, name)?.is_some_and(|route|
            !route.kind_conflict && (route.kind == ModelKind::Chat
                || (route.kind == ModelKind::Unknown && endpoint == EndpointKind::Responses)))
        && model_routes::channels_for(conn, name)?.iter().any(|channel| channel.id == id && channel.enabled))
}

pub async fn tick(state: &SharedState) -> db::Result<()> {
    use crate::prober::{observe_vision, vision_budgets};
    let job = {
        let conn = state.conn();
        let mut job = None;
        'routes: for route in model_routes::list(&conn)? {
            if route.kind_conflict || !matches!(route.kind, ModelKind::Chat | ModelKind::Unknown)
                || db::route_policy::load(&conn, &route.name)?.probe_enabled == Some(false)
            {
                continue;
            }
            for mut channel in model_routes::channels_for(&conn, &route.name)? {
                let Some(row) = channels::get(&conn, channel.id)? else { continue };
                let Some(mapping) = row.models.iter().find(|mapping|
                    tokengo_shared::same_model_name(&mapping.model, &route.name)) else { continue };
                if !channel.enabled || db::provider_pool::source_credential(&conn, channel.id.0)?.is_some_and(|key| !key.enabled)
                    || !crate::protocol_config::background_probe_allowed(&conn, channel.id.0)?
                    || channels::vision_manually_disabled(&conn, channel.id, &mapping.model)?
                    || db::faults::has_fault(&conn, channel.id.0, Some(&route.name))?
                {
                    continue;
                }
                let endpoint = crate::protocol_config::probe_endpoint(&conn, channel.id.0, EndpointKind::Responses)?;
                if route.kind == ModelKind::Unknown && endpoint != EndpointKind::Responses {
                    continue;
                }
                let fingerprint = wire_fingerprint(&row, endpoint);
                let old = conn.query_row(
                    "SELECT fingerprint,tries,next_at,status FROM model_vision_checks WHERE channel_id=?1 AND model_name=?2",
                    rusqlite::params![channel.id.0, route.name],
                    |row| Ok((row.get::<_,String>(0)?, row.get::<_,i64>(1)?, row.get::<_,i64>(2)?, row.get::<_,String>(3)?)),
                ).optional()?;
                let tries = match old {
                    Some((old, tries, next, status)) if old == fingerprint => {
                        if status == "视觉已验证" || tries >= 3 || next > now_ms() {
                            continue;
                        }
                        tries
                    }
                    _ => 0,
                };
                conn.execute(
                    "INSERT INTO model_vision_checks(channel_id,model_name,fingerprint,tries,next_at,status)
                     VALUES(?1,?2,?3,?4,?5,'检测中')
                     ON CONFLICT(channel_id,model_name) DO UPDATE SET
                     fingerprint=excluded.fingerprint,tries=excluded.tries,next_at=excluded.next_at,status='检测中'",
                    rusqlite::params![channel.id.0, route.name, fingerprint, tries + 1, now_ms() + 1_800_000],
                )?;
                channel.headers = channels::headers(&conn, &state.secrets, channel.id)?;
                let secret = channels::secret(&conn, &state.secrets, channel.id)?;
                job = Some((channel, route.name, mapping.model.clone(), endpoint, fingerprint, secret));
                break 'routes;
            }
        }
        job
    };
    let Some((channel, name, mapping_name, endpoint, fingerprint, secret)) = job else { return Ok(()) };
    let sent = channel.model_alias.as_deref().unwrap_or(&mapping_name);
    let mut passed = false;
    let mut status = "视觉未确认，稍后重试".to_string();
    for (attempt, budget) in vision_budgets(endpoint).into_iter().enumerate() {
        if !still_eligible(&state.conn(), channel.id, &name, &mapping_name, endpoint, &fingerprint)? {
            return Ok(());
        }
        let result = observe_vision(state, &channel, secret.as_deref(), endpoint, sent, budget, Duration::from_secs(30)).await;
        match result {
            Ok(result) if (200..300).contains(&result.status) => {
                if result.passed {
                    passed = true;
                    status = "视觉已验证".into();
                    break;
                }
                if attempt == 0 && result.reply.truncated {
                    continue;
                }
                break;
            }
            Ok(result) => {
                status = format!("视觉检测 HTTP {}，稍后重试", result.status);
                break;
            }
            Err(_) => {
                status = "视觉检测连接失败或超时，稍后重试".into();
                break;
            }
        }
    }
    let conn = state.conn();
    if still_eligible(&conn, channel.id, &name, &mapping_name, endpoint, &fingerprint)? {
        if passed {
            channels::set_model_vision(&conn, channel.id, &mapping_name, true)?;
        }
        let current = channels::get(&conn, channel.id)?
            .map(|row| wire_fingerprint(&row, endpoint)).unwrap_or(fingerprint);
        conn.execute(
            "UPDATE model_vision_checks SET status=?3,fingerprint=?4 WHERE channel_id=?1 AND model_name=?2",
            rusqlite::params![channel.id.0, name, status, current],
        )?;
    }
    tracing::info!(protocol = endpoint.path(), "自动测视觉 {name} 渠道 {}：{status}", channel.id.0);
    Ok(())
}

#[cfg(test)]
mod fingerprint_contract_tests {
    use super::*;
    use tokengo_shared::ChannelId;
    const V32_HASH: &str = "11489058105077496160";
    fn legacy_row() -> channels::ChannelRow {
        channels::ChannelRow {
            provider_id: None,
            provider_name: None,
            provider_enabled: true,
            id: ChannelId(9),
            name: "legacy".into(),
            base_url: "https://fixture.invalid/v1".into(),
            enabled: true,
            has_secret: true,
            unwrap_envelope: false,
            max_concurrent: 2,
            priority: 7,
            headers: vec![("x-test".into(), "static".into())],
            models: vec![channels::ModelMapping {
                enabled: true,
                model: "logical".into(),
                upstream: Some("upstream".into()),
                vision: true,
                drop_fields: vec!["vendor".into()],
            }],
        }
    }
    #[test]
    fn fingerprint_keeps_fixed_v32_debug_hash_contract() {
        assert_eq!(fingerprint(&legacy_row()), V32_HASH);
    }
    #[test]
    fn provider_metadata_and_model_switch_do_not_reset_existing_backoff() {
        let original = legacy_row();
        let mut assigned = original.clone();
        assigned.provider_id = Some(12);
        assigned.provider_name = Some("Provider A".into());
        let mut renamed = assigned.clone();
        renamed.provider_name = Some("Provider B".into());
        let mut disabled = renamed.clone();
        disabled.provider_enabled = false;
        let mut mapping_off = disabled.clone();
        mapping_off.models[0].enabled = false;
        for row in [original, assigned, renamed, disabled, mapping_off] {
            // Existing v32 records keep their tries/next_at when the fingerprint matches.
            assert_eq!(fingerprint(&row), V32_HASH);
        }
    }
    #[test]
    fn source_and_vision_contract_changes_still_invalidate_fingerprint() {
        let original = legacy_row();
        let old = fingerprint(&original);
        let mut upstream = original.clone();
        upstream.models[0].upstream = Some("different".into());
        let mut vision = original.clone();
        vision.models[0].vision = false;
        let mut headers = original.clone();
        headers.headers[0].1 = "different".into();
        let mut url = original.clone();
        url.base_url = "https://other.invalid/v1".into();
        let mut dropped = original.clone();
        dropped.models[0].drop_fields.push("another".into());
        let mut connection_off = original.clone();
        connection_off.enabled = false;
        for changed in [upstream, vision, headers, url, dropped, connection_off] {
            assert_ne!(fingerprint(&changed), old);
        }
    }
}
