use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;
use tally_core::ConnectorError;

const TWITCH_GQL_URL: &str = "https://gql.twitch.tv/gql";
const TWITCH_PUBLIC_CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko";

#[derive(Debug, Deserialize)]
struct HelixUsersResponse {
    #[serde(default)]
    data: Vec<HelixUser>,
}

#[derive(Debug, Deserialize)]
struct HelixUser {
    id: String,
}

#[derive(Debug, Deserialize)]
struct HelixChatSendResponse {
    #[serde(default)]
    data: Vec<HelixChatSendResult>,
}

#[derive(Debug, Deserialize)]
struct HelixChatSendResult {
    #[serde(default)]
    is_sent: bool,
    drop_reason: Option<HelixDropReason>,
}

#[derive(Debug, Deserialize)]
struct HelixDropReason {
    code: Option<String>,
    message: Option<String>,
}

/// Normalizes a Twitch OAuth token by trimming whitespace and stripping the `oauth:` prefix.
pub fn normalize_token(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed.strip_prefix("oauth:").unwrap_or(trimmed)
}

/// Extracts a readable error message from a Twitch Helix error response.
pub fn parse_helix_error(status: StatusCode, body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body)
        && let Some(msg) = json
            .get("message")
            .and_then(|v| v.as_str())
            .filter(|s| !s.trim().is_empty())
    {
        return format!("HTTP {}: {}", status.as_u16(), msg.trim());
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        format!("HTTP {}", status.as_u16())
    } else {
        let snippet: String = trimmed.chars().take(160).collect();
        format!("HTTP {}: {snippet}", status.as_u16())
    }
}

/// Parses viewer count and live state from `/helix/streams`.
pub fn parse_helix_streams_viewers(json: &serde_json::Value) -> Option<(u64, bool)> {
    let data = json.get("data")?.as_array()?;
    let Some(stream) = data.first() else {
        return Some((0, false));
    };
    let count = stream
        .get("viewer_count")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Some((count, true))
}

/// Parses viewer count and live state from Twitch's public GQL stream query.
pub fn parse_twitch_gql_viewers(json: &serde_json::Value) -> Option<(u64, bool)> {
    let user = json.get("data")?.get("user")?;
    if user.is_null() {
        return None;
    }
    let stream = user.get("stream");
    let Some(stream_obj) = stream.filter(|s| !s.is_null()) else {
        return Some((0, false));
    };
    let count = stream_obj
        .get("viewersCount")
        .and_then(|v| v.as_u64())
        .unwrap_or(0);
    Some((count, true))
}

/// HTTP client for Twitch Helix chat, moderation, and stream viewer endpoints.
pub struct TwitchHelixClient {
    http: reqwest::Client,
}

impl TwitchHelixClient {
    pub fn new() -> Result<Self, ConnectorError> {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .user_agent("TallyChat/0.1")
            .build()
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        Ok(Self { http })
    }

    pub async fn resolve_self_user_id(
        &self,
        token: &str,
        client_id: &str,
    ) -> Result<String, ConnectorError> {
        let tok = normalize_token(token);
        let res = self
            .http
            .get("https://api.twitch.tv/helix/users")
            .bearer_auth(tok)
            .header("Client-Id", client_id.trim())
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let status = res.status();
        let body = res
            .text()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        if !status.is_success() {
            return Err(map_status_err(status, &body));
        }
        let parsed: HelixUsersResponse = serde_json::from_str(&body)
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        parsed
            .data
            .into_iter()
            .next()
            .map(|u| u.id)
            .ok_or_else(|| ConnectorError::InvalidConfig("Не удалось определить ID вашего аккаунта Twitch".into()))
    }

    pub async fn resolve_user_id(
        &self,
        login: &str,
        token: &str,
        client_id: &str,
    ) -> Result<String, ConnectorError> {
        let clean_login = login.trim().trim_start_matches('#').to_lowercase();
        let tok = normalize_token(token);
        let res = self
            .http
            .get(format!("https://api.twitch.tv/helix/users?login={clean_login}"))
            .bearer_auth(tok)
            .header("Client-Id", client_id.trim())
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let status = res.status();
        let body = res
            .text()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        if !status.is_success() {
            return Err(map_status_err(status, &body));
        }
        let parsed: HelixUsersResponse = serde_json::from_str(&body)
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        parsed
            .data
            .into_iter()
            .next()
            .map(|u| u.id)
            .ok_or_else(|| ConnectorError::InvalidConfig(format!("Пользователь Twitch '{clean_login}' не найден")))
    }

    pub async fn send_chat_message(
        &self,
        channel_login: &str,
        text: &str,
        token: &str,
        client_id: &str,
    ) -> Result<(), ConnectorError> {
        let tok = normalize_token(token);
        let sender_id = self.resolve_self_user_id(tok, client_id).await?;
        let broadcaster_id = self.resolve_user_id(channel_login, tok, client_id).await?;

        let payload = serde_json::json!({
            "broadcaster_id": broadcaster_id,
            "sender_id": sender_id,
            "message": text,
        });

        let res = self
            .http
            .post("https://api.twitch.tv/helix/chat/messages")
            .bearer_auth(tok)
            .header("Client-Id", client_id.trim())
            .json(&payload)
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let status = res.status();
        let body = res
            .text()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;
        if !status.is_success() {
            return Err(map_status_err(status, &body));
        }

        if let Ok(parsed) = serde_json::from_str::<HelixChatSendResponse>(&body)
            && let Some(first) = parsed.data.first()
            && !first.is_sent
        {
            let reason = first
                .drop_reason
                .as_ref()
                .and_then(|d| d.message.as_deref().or(d.code.as_deref()))
                .unwrap_or("сообщение отклонено Twitch");
            return Err(ConnectorError::Connection(format!("Twitch не отправил сообщение: {reason}")));
        }
        Ok(())
    }

    pub async fn delete_message(
        &self,
        channel_login: &str,
        message_id: &str,
        token: &str,
        client_id: &str,
    ) -> Result<(), ConnectorError> {
        let tok = normalize_token(token);
        let moderator_id = self.resolve_self_user_id(tok, client_id).await?;
        let broadcaster_id = self.resolve_user_id(channel_login, tok, client_id).await?;

        let res = self
            .http
            .delete("https://api.twitch.tv/helix/moderation/chat")
            .bearer_auth(tok)
            .header("Client-Id", client_id.trim())
            .query(&[
                ("broadcaster_id", broadcaster_id.as_str()),
                ("moderator_id", moderator_id.as_str()),
                ("message_id", message_id.trim()),
            ])
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(map_status_err(status, &body));
        }
        Ok(())
    }

    pub async fn ban_or_timeout_user(
        &self,
        channel_login: &str,
        target_login: &str,
        duration_secs: Option<u64>,
        reason: &str,
        token: &str,
        client_id: &str,
    ) -> Result<(), ConnectorError> {
        let tok = normalize_token(token);
        let moderator_id = self.resolve_self_user_id(tok, client_id).await?;
        let broadcaster_id = self.resolve_user_id(channel_login, tok, client_id).await?;
        let target_id = self.resolve_user_id(target_login, tok, client_id).await?;

        let mut data_obj = serde_json::json!({
            "user_id": target_id,
            "reason": reason,
        });
        if let Some(dur) = duration_secs {
            data_obj["duration"] = serde_json::Value::from(dur.clamp(1, 1_209_600));
        }
        let payload = serde_json::json!({ "data": data_obj });

        let res = self
            .http
            .post("https://api.twitch.tv/helix/moderation/bans")
            .bearer_auth(tok)
            .header("Client-Id", client_id.trim())
            .query(&[
                ("broadcaster_id", broadcaster_id.as_str()),
                ("moderator_id", moderator_id.as_str()),
            ])
            .json(&payload)
            .send()
            .await
            .map_err(|e| ConnectorError::Connection(e.to_string()))?;

        let status = res.status();
        if !status.is_success() {
            let body = res.text().await.unwrap_or_default();
            return Err(map_status_err(status, &body));
        }
        Ok(())
    }

    pub async fn fetch_stream_viewers(
        &self,
        channel_login: &str,
        token: Option<&str>,
        client_id: Option<&str>,
    ) -> Option<(u64, bool)> {
        let login = channel_login.trim().trim_start_matches('#').to_lowercase();
        if login.is_empty() {
            return None;
        }

        if let (Some(raw_tok), Some(raw_cid)) = (token, client_id) {
            let tok = normalize_token(raw_tok);
            let cid = raw_cid.trim();
            if !tok.is_empty()
                && !cid.is_empty()
                && let Ok(res) = self
                    .http
                    .get("https://api.twitch.tv/helix/streams")
                    .query(&[("user_login", login.as_str())])
                    .bearer_auth(tok)
                    .header("Client-Id", cid)
                    .send()
                    .await
                && res.status().is_success()
                && let Ok(json) = res.json::<serde_json::Value>().await
                && let Some(parsed) = parse_helix_streams_viewers(&json)
            {
                return Some(parsed);
            }
        }

        let query = serde_json::json!({
            "query": "query($login:String!){user(login:$login){stream{viewersCount}}}",
            "variables": { "login": login }
        });
        let res = self
            .http
            .post(TWITCH_GQL_URL)
            .header("Client-Id", TWITCH_PUBLIC_CLIENT_ID)
            .json(&query)
            .send()
            .await
            .ok()?;
        if !res.status().is_success() {
            return None;
        }
        let json: serde_json::Value = res.json().await.ok()?;
        parse_twitch_gql_viewers(&json)
    }
}

fn map_status_err(status: StatusCode, body: &str) -> ConnectorError {
    let reason = parse_helix_error(status, body);
    if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        ConnectorError::AuthFailed {
            platform: "Twitch".into(),
            reason,
        }
    } else {
        ConnectorError::Connection(reason)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_oauth_prefix_and_whitespace() {
        assert_eq!(normalize_token("  oauth:abc123  "), "abc123");
        assert_eq!(normalize_token("xyz789"), "xyz789");
    }

    #[test]
    fn parses_helix_error_json_and_plain_text() {
        let msg = parse_helix_error(
            StatusCode::FORBIDDEN,
            r#"{"error":"Forbidden","status":403,"message":"Missing scope"}"#,
        );
        assert_eq!(msg, "HTTP 403: Missing scope");

        let plain = parse_helix_error(StatusCode::BAD_REQUEST, "bad payload");
        assert_eq!(plain, "HTTP 400: bad payload");
    }

    #[test]
    fn parses_helix_streams_and_offline() {
        let live = serde_json::json!({ "data": [{ "viewer_count": 321 }] });
        assert_eq!(parse_helix_streams_viewers(&live), Some((321, true)));

        let offline = serde_json::json!({ "data": [] });
        assert_eq!(parse_helix_streams_viewers(&offline), Some((0, false)));
    }

    #[test]
    fn parses_twitch_gql_live_and_offline() {
        let live = serde_json::json!({
            "data": { "user": { "stream": { "viewersCount": 1480 } } }
        });
        assert_eq!(parse_twitch_gql_viewers(&live), Some((1480, true)));

        let offline = serde_json::json!({
            "data": { "user": { "stream": null } }
        });
        assert_eq!(parse_twitch_gql_viewers(&offline), Some((0, false)));

        let missing = serde_json::json!({ "data": { "user": null } });
        assert_eq!(parse_twitch_gql_viewers(&missing), None);
    }
}
