use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use serde::Deserialize;
use tally_core::{EmoteEntry, EmoteMap, EmoteProvider};
use tokio::sync::{Mutex, RwLock};
use tracing::{info, warn};

const SEVEN_TV_GLOBAL_URL: &str = "https://7tv.io/v3/emote-sets/global";
const BTTV_GLOBAL_URL: &str = "https://api.betterttv.net/3/cached/emotes/global";
const FFZ_GLOBAL_URL: &str = "https://api.frankerfacez.com/v1/set/global";

#[derive(Debug, Deserialize)]
struct SevenTvEmoteSet {
    #[serde(default)]
    emotes: Vec<SevenTvEmote>,
}

#[derive(Debug, Deserialize)]
struct SevenTvUserResponse {
    emote_set: Option<SevenTvEmoteSet>,
}

#[derive(Debug, Deserialize)]
struct SevenTvEmote {
    id: String,
    name: String,
    data: Option<SevenTvEmoteData>,
}

#[derive(Debug, Deserialize)]
struct SevenTvEmoteData {
    #[serde(default)]
    animated: bool,
}

#[derive(Debug, Deserialize)]
struct BttvEmote {
    id: String,
    code: String,
    #[serde(default)]
    animated: bool,
}

#[derive(Debug, Deserialize)]
struct BttvUserResponse {
    #[serde(rename = "channelEmotes", default)]
    channel_emotes: Vec<BttvEmote>,
    #[serde(rename = "sharedEmotes", default)]
    shared_emotes: Vec<BttvEmote>,
}

#[derive(Debug, Deserialize)]
struct FfzResponse {
    #[serde(default)]
    sets: HashMap<String, FfzSet>,
}

#[derive(Debug, Deserialize)]
struct FfzSet {
    #[serde(default)]
    emoticons: Vec<FfzEmote>,
}

#[derive(Debug, Deserialize)]
struct FfzEmote {
    name: String,
    urls: HashMap<String, String>,
}

fn build_http_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(6))
        .user_agent("TallyChat/0.1")
        .build()
        .ok()
}

fn push_ffz_sets(map: &mut EmoteMap, sets: HashMap<String, FfzSet>) -> usize {
    let mut count = 0usize;
    for set in sets.into_values() {
        for emote in set.emoticons {
            let best_url = emote
                .urls
                .get("2")
                .or_else(|| emote.urls.get("1"))
                .or_else(|| emote.urls.values().next());
            if let Some(raw_url) = best_url {
                let url = if raw_url.starts_with("//") {
                    format!("https:{raw_url}")
                } else {
                    raw_url.clone()
                };
                map.insert(EmoteEntry {
                    code: emote.name,
                    url,
                    provider: EmoteProvider::Ffz,
                    animated: false,
                });
                count += 1;
            }
        }
    }
    count
}

async fn fetch_7tv_global(client: &reqwest::Client) -> EmoteMap {
    let mut out = EmoteMap::new();
    let res = match client.get(SEVEN_TV_GLOBAL_URL).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            warn!("7TV global returned HTTP {}", r.status());
            return out;
        }
        Err(err) => {
            warn!("7TV global unavailable: {err}");
            return out;
        }
    };
    if let Ok(payload) = res.json::<SevenTvEmoteSet>().await {
        for emote in payload.emotes {
            let animated = emote.data.is_some_and(|d| d.animated);
            out.insert(EmoteEntry {
                code: emote.name,
                url: format!("https://cdn.7tv.app/emote/{}/1x.webp", emote.id),
                provider: EmoteProvider::SevenTv,
                animated,
            });
        }
    }
    out
}

async fn fetch_bttv_global(client: &reqwest::Client) -> EmoteMap {
    let mut out = EmoteMap::new();
    let res = match client.get(BTTV_GLOBAL_URL).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            warn!("BTTV global returned HTTP {}", r.status());
            return out;
        }
        Err(err) => {
            warn!("BTTV global unavailable: {err}");
            return out;
        }
    };
    if let Ok(emotes) = res.json::<Vec<BttvEmote>>().await {
        for emote in emotes {
            out.insert(EmoteEntry {
                code: emote.code,
                url: format!("https://cdn.betterttv.net/emote/{}/1x", emote.id),
                provider: EmoteProvider::Bttv,
                animated: emote.animated,
            });
        }
    }
    out
}

async fn fetch_ffz_global(client: &reqwest::Client) -> EmoteMap {
    let mut out = EmoteMap::new();
    let res = match client.get(FFZ_GLOBAL_URL).send().await {
        Ok(r) if r.status().is_success() => r,
        Ok(r) => {
            warn!("FFZ global returned HTTP {}", r.status());
            return out;
        }
        Err(err) => {
            warn!("FFZ global unavailable: {err}");
            return out;
        }
    };
    if let Ok(payload) = res.json::<FfzResponse>().await {
        let _ = push_ffz_sets(&mut out, payload.sets);
    }
    out
}

/// Fetches global 7TV, BTTV, and FFZ emotes concurrently and degrades cleanly offline.
pub async fn load_global_emotes(target: Arc<RwLock<EmoteMap>>) -> usize {
    let Some(client) = build_http_client() else {
        return 0;
    };

    let (seven_tv, bttv, ffz) = tokio::join!(
        fetch_7tv_global(&client),
        fetch_bttv_global(&client),
        fetch_ffz_global(&client),
    );

    let loaded_7tv = seven_tv.len();
    let loaded_bttv = bttv.len();
    let loaded_ffz = ffz.len();

    let total = {
        let mut map = target.write().await;
        map.merge(ffz);
        map.merge(bttv);
        map.merge(seven_tv);
        map.len()
    };

    info!("loaded global emotes (7TV={loaded_7tv}, BTTV={loaded_bttv}, FFZ={loaded_ffz}, total={total})");
    total
}

/// Tracks which Twitch room IDs already had their channel emotes loaded.
#[derive(Clone, Default)]
pub struct ChannelEmoteCache {
    loaded_rooms: Arc<Mutex<HashSet<String>>>,
}

impl ChannelEmoteCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn mark_loading(&self, room_id: &str) -> bool {
        self.loaded_rooms.lock().await.insert(room_id.to_owned())
    }
}

async fn fetch_7tv_channel(client: &reqwest::Client, room_id: &str) -> EmoteMap {
    let mut out = EmoteMap::new();
    let url = format!("https://7tv.io/v3/users/twitch/{room_id}");
    if let Ok(res) = client.get(&url).send().await
        && res.status().is_success()
        && let Ok(payload) = res.json::<SevenTvUserResponse>().await
        && let Some(set) = payload.emote_set
    {
        for emote in set.emotes {
            let animated = emote.data.is_some_and(|d| d.animated);
            out.insert(EmoteEntry {
                code: emote.name,
                url: format!("https://cdn.7tv.app/emote/{}/1x.webp", emote.id),
                provider: EmoteProvider::SevenTv,
                animated,
            });
        }
    }
    out
}

async fn fetch_bttv_channel(client: &reqwest::Client, room_id: &str) -> EmoteMap {
    let mut out = EmoteMap::new();
    let url = format!("https://api.betterttv.net/3/cached/users/twitch/{room_id}");
    if let Ok(res) = client.get(&url).send().await
        && res.status().is_success()
        && let Ok(payload) = res.json::<BttvUserResponse>().await
    {
        for emote in payload
            .channel_emotes
            .into_iter()
            .chain(payload.shared_emotes)
        {
            out.insert(EmoteEntry {
                code: emote.code,
                url: format!("https://cdn.betterttv.net/emote/{}/1x", emote.id),
                provider: EmoteProvider::Bttv,
                animated: emote.animated,
            });
        }
    }
    out
}

async fn fetch_ffz_channel(client: &reqwest::Client, room_id: &str) -> EmoteMap {
    let mut out = EmoteMap::new();
    let url = format!("https://api.frankerfacez.com/v1/room/id/{room_id}");
    if let Ok(res) = client.get(&url).send().await
        && res.status().is_success()
        && let Ok(payload) = res.json::<FfzResponse>().await
    {
        let _ = push_ffz_sets(&mut out, payload.sets);
    }
    out
}

/// Fetches channel-specific 7TV, BTTV, and FFZ emotes for a Twitch `room-id`.
pub async fn load_twitch_channel_emotes(room_id: &str, target: Arc<RwLock<EmoteMap>>) -> usize {
    let Some(client) = build_http_client() else {
        return 0;
    };

    let (seven_tv, bttv, ffz) = tokio::join!(
        fetch_7tv_channel(&client, room_id),
        fetch_bttv_channel(&client, room_id),
        fetch_ffz_channel(&client, room_id),
    );

    let added = seven_tv.len() + bttv.len() + ffz.len();
    if added > 0 {
        let mut map = target.write().await;
        map.merge(ffz);
        map.merge(bttv);
        map.merge(seven_tv);
        info!("loaded {added} channel emotes for Twitch room {room_id}");
    }
    added
}
