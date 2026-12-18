//! Wizards 2: a turn-based arena for two to four, installable as an app.
//!
//! `cargo run --release -- [SERVER_URL]`
//!
//! SERVER_URL defaults to `ws://127.0.0.1:9000`, a self-host on this machine;
//! elsewhere pass the host's `quic://` share string. The key is kept in
//! `wizards2.key` (or `WIZARDS2_KEY_FILE`) so every guild pins the same app.

mod game;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gromi_bot::protocol::{
    ActivityCapability, ActivityInstance, ActivityManifest, ActivityRole, AppManifest, Id,
    ServerMessage, MAX_ACTIVITY_DATA,
};
use gromi_bot::{Bot, BotIdentity};
use game::Game;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// Bump with every change to `index.html`: a host keeps a manifest only if it
/// is newer than the one it holds.
const VERSION: u64 = 89;
const BUNDLE: &str = include_str!("index.html");
const MAX_ACTION_BYTES: usize = 1024;
const ACTIONS_PER_SECOND: u8 = 10;

fn manifest() -> AppManifest {
    AppManifest {
        name: "Wizards 2".into(),
        description: "A turn-based isometric arena for 2 to 4 players on Gromi. Draw and fuse spell cards, combine terrain effects and battle in Free for All or 2 vs 2.".into(),
        icon: "\u{1F9D9}".into(),
        version: VERSION,
        permissions: Vec::new(),
        intents: Vec::new(),
        commands: Vec::new(),
        agent: None,
        activity: Some(ActivityManifest {
            sha256: hex::encode(Sha256::digest(BUNDLE.as_bytes())),
            capabilities: vec![ActivityCapability::Instance],
            max_players: game::MAX_PLAYERS as u8,
            url: None,
        }),
    }
}

fn identity() -> Result<BotIdentity, Box<dyn std::error::Error>> {
    let path = std::env::var("WIZARDS2_KEY_FILE").unwrap_or_else(|_| "wizards2.key".into());
    use std::io::{ErrorKind, Write};

    match std::fs::read_to_string(&path) {
        Ok(secret) => return Ok(BotIdentity::from_base58_secret(secret.trim())?),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }

    let id = BotIdentity::generate();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(&path)?.write_all(id.secret_base58().as_bytes())?;
    eprintln!("Made a new key and saved it to {path}. Keep it: guilds install this key.");
    Ok(id)
}

struct Table {
    channel_id: Id,
    game: Game,
    players: Vec<String>,
    audience: Vec<String>,
    requests: HashMap<String, RequestWindow>,
}

#[derive(Default)]
struct RequestWindow {
    start: Option<Instant>,
    count: u8,
}

impl RequestWindow {
    fn allow(&mut self, now: Instant) -> bool {
        if self.start.is_none_or(|start| now.duration_since(start) >= Duration::from_secs(1)) {
            self.start = Some(now);
            self.count = 0;
        }
        if self.count >= ACTIONS_PER_SECOND {
            return false;
        }
        self.count += 1;
        true
    }
}

impl Table {
    fn receive_action(&mut self, from: &str, data: &str, now: Instant) -> Option<Value> {
        if !self.audience.iter().any(|viewer| viewer == from) {
            return None;
        }
        if !self.requests.entry(from.to_owned()).or_default().allow(now)
            || data.len() > MAX_ACTION_BYTES
        {
            return None;
        }
        let message: Value = serde_json::from_str(data).ok()?;
        match message["t"].as_str()? {
            "hello" => Some(message),
            "start" | "move" | "attack" | "terrain" | "fuse" | "shield" | "end"
                if self.players.iter().any(|player| player == from) => Some(message),
            _ => None,
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let server = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("SERVER_URL").ok())
        .unwrap_or_else(|| "ws://127.0.0.1:9000".into());
    let id = identity()?;
    let m = manifest();
    eprintln!("Wizards 2 v{VERSION}");
    eprintln!(
        "  app key (paste into Integrations ' Install an app): {}",
        id.pubkey()
    );
    eprintln!(
        "  the activity reaches the host by itself; its sha256 is {}",
        m.activity.as_ref().map(|a| a.sha256.as_str()).unwrap_or("")
    );
    loop {
        match run(&server, &id).await {
            Ok(()) => eprintln!("the host closed the connection; reconnecting in 5 s"),
            Err(e) => eprintln!("{e}; reconnecting in 5 s"),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn run(server: &str, id: &BotIdentity) -> Result<(), Box<dyn std::error::Error>> {
    let mut bot = Bot::connect(server, id, "Wizards 2").await?;
    bot.register_manifest(id, &manifest()).await?;
    eprintln!("connected to {server}");
    let mut tables: HashMap<Id, Table> = HashMap::new();
    let mut tick = tokio::time::interval(Duration::from_millis(100));
    loop {
        tokio::select! {
            event = bot.next_event() => match event {
                None => return Ok(()),
                Some(ServerMessage::ActivityInstances { channel_id, instances }) => {
                    for changed in sync(&mut tables, channel_id, instances) {
                        broadcast(&mut bot, &tables, changed).await?;
                    }
                }
                Some(ServerMessage::ActivityEvent { instance_id, from, data }) => {
                    act(&mut bot, &mut tables, instance_id, &from, &data).await?;
                }
                Some(ServerMessage::BundleWanted { sha256 }) => {
                    if manifest().activity.is_some_and(|a| a.sha256 == sha256) {
                        bot.offer_bundle(BUNDLE.as_bytes()).await?;
                        eprintln!("sent the activity to the host");
                    }
                }
                Some(ServerMessage::Error { message }) => eprintln!("host: {message}"),
                Some(_) => {}
            },
            _ = tick.tick() => {
                let now = Instant::now();
                for (&instance_id, table) in &mut tables {
                    if table.game.expire_turn(now) {
                        send_table(&mut bot, instance_id, table).await?;
                    }
                }
            }
        }
    }
}

/// The host sends every instance of this app in a channel; one missing from
/// the list has ended, and a player missing from one has left.
fn sync(
    tables: &mut HashMap<Id, Table>,
    channel_id: Id,
    instances: Vec<ActivityInstance>,
) -> Vec<Id> {
    tables.retain(|id, t| t.channel_id != channel_id || instances.iter().any(|i| i.id == *id));
    let mut changed = Vec::new();
    for instance in instances {
        let players: Vec<String> = instance
            .participants
            .iter()
            .filter(|p| p.role == ActivityRole::Player)
            .map(|p| p.pubkey.clone())
            .collect();
        let table = tables.entry(instance.id).or_insert_with(|| Table {
            channel_id,
            game: Game::default(),
            players: Vec::new(),
            audience: Vec::new(),
            requests: HashMap::new(),
        });
        let gone: Vec<String> = table
            .game
            .wizards
            .iter()
            .map(|w| w.key.clone())
            .filter(|k| !players.contains(k))
            .collect();
        for key in gone {
            table.game.forfeit(&key);
        }

        table.players = players;
        table.audience = instance.participants.iter().map(|p| p.pubkey.clone()).collect();
        table.requests.retain(|viewer, _| table.audience.contains(viewer));
        changed.push(instance.id);
    }
    changed
}

fn coordinate(value: &Value) -> Option<i32> {
    i32::try_from(value.as_i64()?).ok()
}

async fn act(
    bot: &mut Bot,
    tables: &mut HashMap<Id, Table>,
    instance_id: Id,
    from: &str,
    data: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let Some(table) = tables.get_mut(&instance_id) else {
        return Ok(());
    };
    let now = Instant::now();
    let Some(msg) = table.receive_action(from, data, now) else { return Ok(()); };
    if table.game.expire_turn(now) {
        return broadcast(bot, tables, instance_id).await;
    }
    let mut rng = rand::thread_rng();
    let outcome = match msg["t"].as_str() {
        Some("start") => {
            match msg["mode"].as_str() {
                Some("teams") => table.game.start_mode(&table.players, true, &mut rng),
                Some("free_for_all") | None => table.game.start(&table.players, &mut rng),
                _ => Err("choose a game mode".into()),
            }
        }
        Some("move") => match (coordinate(&msg["x"]), coordinate(&msg["y"])) {
            (Some(x), Some(y)) => table.game.step(from, x, y),
            _ => Err("choose a reachable tile".into()),
        },
        Some("attack") => match msg["spell"].as_str().and_then(game::Spell::parse) {
            Some(spell) => table.game.attack(from, msg["target"].as_str().unwrap_or(""), spell, &mut rng),
            None => Err("choose an attack spell".into()),
        },
        Some("terrain") => match (
            coordinate(&msg["x"]),
            coordinate(&msg["y"]),
            msg["spell"].as_str().and_then(game::Spell::parse),
        ) {
            (Some(x), Some(y), Some(spell)) => table.game.cast_terrain(from, x, y, spell),
            _ => Err("choose a terrain tile and a spell".into()),
        },
        Some("fuse") => match msg["spell"].as_str().and_then(game::Card::parse) {
            Some(spell) => table.game.fuse_cards(from, spell),
            None => Err("choose two matching spell cards".into()),
        },
        Some("shield") => table.game.shield(from),
        Some("end") => table.game.end_by_player(from),
        Some("hello") => {
            return send_state(bot, instance_id, from, &table.game.state_for(from)).await;
        }
        _ => return Ok(()),
    };
    match outcome {
        Ok(()) => broadcast(bot, tables, instance_id).await,
        Err(message) => {
            let reply = json!({ "t": "error", "message": message }).to_string();
            bot.activity_send(instance_id, Some(from), &reply).await?;
            Ok(())
        }
    }
}

async fn broadcast(
    bot: &mut Bot,
    tables: &HashMap<Id, Table>,
    instance_id: Id,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(t) = tables.get(&instance_id) {
        send_table(bot, instance_id, t).await?;
    }
    Ok(())
}

async fn send_table(
    bot: &mut Bot,
    instance_id: Id,
    table: &Table,
) -> Result<(), Box<dyn std::error::Error>> {
    let public = table.game.state();
    for viewer in &table.audience {
        let state = table.game.personalize(public.clone(), viewer);
        send_state(bot, instance_id, viewer, &state).await?;
    }
    Ok(())
}

// Each part is itself a JSON message. Serialized JSON has no raw control
// characters, so embedding it as a string can at most double its byte length.
fn state_messages(state: &Value) -> Vec<String> {
    let serialized = state.to_string();
    if serialized.len() <= MAX_ACTIVITY_DATA {
        return vec![serialized];
    }
    let mut rest = serialized.as_str();
    let mut messages = Vec::new();
    while !rest.is_empty() {
        let n = rest.floor_char_boundary((MAX_ACTIVITY_DATA - 128) / 2);
        let (part, tail) = rest.split_at(n);
        messages.push(json!({
            "t": "state_part", "seq": state["seq"], "index": messages.len(),
            "data": part, "done": tail.is_empty(),
        }).to_string());
        rest = tail;
    }
    messages
}

async fn send_state(
    bot: &mut Bot, instance_id: Id, viewer: &str, state: &Value,
) -> Result<(), Box<dyn std::error::Error>> {
    for message in state_messages(state) {
        bot.activity_send(instance_id, Some(viewer), &message).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snapshots_fit_the_host_limit_and_round_trip_without_splitting_unicode() {
        let lobby = Game::default().state_for("viewer");
        assert_eq!(state_messages(&lobby), [lobby.to_string()]);
        let state = json!({"seq": u64::MAX, "t": "state", "log": ["🧙\"\\".repeat(9000)]});
        let messages = state_messages(&state);
        assert!(messages.len() > 1);
        let mut joined = String::new();
        for (index, raw) in messages.iter().enumerate() {
            assert!(raw.len() <= MAX_ACTIVITY_DATA);
            let part: Value = serde_json::from_str(raw).unwrap();
            assert_eq!(part["index"], index);
            assert_eq!(part["seq"], state["seq"]);
            assert_eq!(part["done"], index + 1 == messages.len());
            joined.push_str(part["data"].as_str().unwrap());
        }
        assert_eq!(joined, state.to_string());
    }

    #[test]
    fn activity_meets_gromi_manifest_and_bundle_requirements() {
        use gromi_bot::protocol::{MAX_BUNDLE_BYTES, validate_manifest};

        let app = validate_manifest(manifest()).expect("Gromi should accept the manifest");
        let activity = app.activity.expect("Wizards 2 must register an activity");
        assert_eq!(activity.max_players as usize, game::MAX_PLAYERS);
        assert!(activity.capabilities.contains(&ActivityCapability::Instance));
        assert!(BUNDLE.len() <= MAX_BUNDLE_BYTES);
    }

    #[test]
    fn action_intake_checks_membership_size_json_and_rate() {
        let now = Instant::now();
        let mut table = Table {
            channel_id: Default::default(),
            game: Game::default(),
            players: vec!["player".into()],
            audience: vec!["player".into(), "viewer".into()],
            requests: HashMap::new(),
        };
        assert!(table.receive_action("outsider", r#"{"t":"hello"}"#, now).is_none());
        assert!(!table.requests.contains_key("outsider"));
        assert!(table.receive_action("viewer", r#"{"t":"end"}"#, now).is_none());
        assert!(table.receive_action("viewer", r#"{"t":"hello"}"#, now).is_some());
        assert!(table.receive_action("player", &" ".repeat(MAX_ACTION_BYTES + 1), now).is_none());
        assert!(table.receive_action("player", "{", now).is_none());
        assert!(table.receive_action("player", "[]", now).is_none());
        assert!(table.receive_action("player", r#"{"t":"unknown"}"#, now).is_none());
        for _ in 4..ACTIONS_PER_SECOND {
            assert!(table.receive_action("player", r#"{"t":"end"}"#, now).is_some());
        }
        for _ in 0..1000 {
            assert!(table.receive_action("player", r#"{"t":"end"}"#, now).is_none());
        }
        assert!(table.receive_action("viewer", r#"{"t":"hello"}"#, now).is_some());
        assert!(table.receive_action("player", r#"{"t":"end"}"#, now + Duration::from_secs(1)).is_some());
    }
}
