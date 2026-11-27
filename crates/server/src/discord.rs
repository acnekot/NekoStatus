//! Optional Discord gateway bot (`--features discord-bot`).
//!
//! Requires a bot in at least one guild you are also in, with the
//! **Presence** privileged intent enabled in the developer portal. It watches
//! `PRESENCE_UPDATE` and `VOICE_STATE_UPDATE` for your user id only and feeds
//! a [`DiscordPresence`] into the inference engine. No user tokens.

use std::collections::HashMap;

use nekostatus_protocol::{
    DiscordActivity, DiscordActivityKind, DiscordPresence, DiscordStatus, DiscordVoice,
};
use twilight_gateway::{Event, EventTypeFlags, Intents, Shard, ShardId, StreamExt as _};
use twilight_model::gateway::payload::incoming::GuildCreate;
use twilight_model::gateway::presence::{Activity, ActivityType, Presence, Status};
use twilight_model::id::Id;
use twilight_model::id::marker::{ChannelMarker, GuildMarker, UserMarker};
use twilight_model::voice::VoiceState;

use crate::state::{AppState, now_ms};

#[derive(Default)]
struct Tracker {
    guild_names: HashMap<Id<GuildMarker>, String>,
    channel_names: HashMap<Id<ChannelMarker>, String>,
    presence: DiscordPresence,
}

fn map_status(s: Status) -> DiscordStatus {
    match s {
        Status::Online => DiscordStatus::Online,
        Status::Idle => DiscordStatus::Idle,
        Status::DoNotDisturb => DiscordStatus::Dnd,
        _ => DiscordStatus::Offline,
    }
}

fn map_activity(a: &Activity) -> Option<DiscordActivity> {
    let kind = match a.kind {
        ActivityType::Playing => DiscordActivityKind::Playing,
        ActivityType::Streaming => DiscordActivityKind::Streaming,
        ActivityType::Listening => DiscordActivityKind::Listening,
        ActivityType::Watching => DiscordActivityKind::Watching,
        ActivityType::Custom => DiscordActivityKind::Custom,
        ActivityType::Competing => DiscordActivityKind::Competing,
        _ => return None,
    };
    Some(DiscordActivity {
        kind,
        name: a.name.clone(),
        details: a.details.clone(),
        state: a.state.clone(),
        started_at: a
            .timestamps
            .as_ref()
            .and_then(|t| t.start)
            .map(|s| s as i64),
    })
}

impl Tracker {
    fn apply_presence(&mut self, p: &Presence) {
        self.presence.status = map_status(p.status);
        self.presence.activities = p.activities.iter().filter_map(map_activity).collect();
        self.presence.updated_at = now_ms();
    }

    fn apply_voice(&mut self, v: &VoiceState) {
        self.presence.voice = v.channel_id.map(|c| DiscordVoice {
            channel: self.channel_names.get(&c).cloned(),
            guild: v.guild_id.and_then(|g| self.guild_names.get(&g).cloned()),
            self_mute: v.self_mute,
            self_deaf: v.self_deaf,
            streaming: v.self_stream,
        });
        self.presence.updated_at = now_ms();
    }
}

pub async fn run(state: AppState, token: String, user_id: u64) {
    let me: Id<UserMarker> = match Id::new_checked(user_id) {
        Some(id) => id,
        None => {
            tracing::warn!("discord.user_id must be non-zero; bot disabled");
            return;
        }
    };
    let intents = Intents::GUILDS | Intents::GUILD_PRESENCES | Intents::GUILD_VOICE_STATES;
    let mut shard = Shard::new(ShardId::ONE, token, intents);
    let mut t = Tracker::default();
    tracing::info!("discord bot connecting");

    while let Some(item) = shard.next_event(EventTypeFlags::all()).await {
        let event = match item {
            Ok(e) => e,
            Err(e) => {
                tracing::warn!("discord gateway: {e}");
                continue;
            }
        };
        let changed = match event {
            Event::Ready(_) => {
                tracing::info!("discord bot ready");
                false
            }
            Event::GuildCreate(g) => match *g {
                GuildCreate::Available(guild) => {
                    t.guild_names.insert(guild.id, guild.name.clone());
                    for c in &guild.channels {
                        if let Some(n) = &c.name {
                            t.channel_names.insert(c.id, n.clone());
                        }
                    }
                    let mut hit = false;
                    if let Some(p) = guild.presences.iter().find(|p| p.user.id() == me) {
                        t.apply_presence(p);
                        hit = true;
                    }
                    if let Some(v) = guild.voice_states.iter().find(|v| v.user_id == me) {
                        let mut v = v.clone();
                        v.guild_id.get_or_insert(guild.id);
                        t.apply_voice(&v);
                        hit = true;
                    }
                    hit
                }
                _ => false,
            },
            Event::ChannelCreate(c) => {
                if let Some(n) = &c.name {
                    t.channel_names.insert(c.id, n.clone());
                }
                false
            }
            Event::ChannelUpdate(c) => {
                if let Some(n) = &c.name {
                    t.channel_names.insert(c.id, n.clone());
                }
                false
            }
            Event::PresenceUpdate(p) if p.0.user.id() == me => {
                t.apply_presence(&p.0);
                true
            }
            Event::VoiceStateUpdate(v) if v.0.user_id == me => {
                t.apply_voice(&v.0);
                true
            }
            _ => false,
        };
        if changed {
            state
                .core
                .lock()
                .expect("lock")
                .set_discord(Some(t.presence.clone()));
            state.refresh(now_ms()).await;
        }
    }
    tracing::warn!("discord gateway stream ended");
}
