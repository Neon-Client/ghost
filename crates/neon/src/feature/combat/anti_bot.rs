use std::{
    collections::{HashMap, HashSet},
    time::{Duration, Instant},
};

use jni::Env;
use neon_sdk::{Entity, InboundPacketKind, Minecraft, ReceivePacket, SdkError, TabEntry};
use parking_lot::Mutex;

use crate::{
    feature::{Category, Feature, Listed, Metadata, MultiChoice},
    options, settings,
};

static BOTS: Mutex<Vec<i32>> = Mutex::new(Vec::new());

const PACKET_THRESHOLD: u32 = 20;
const PACKET_WINDOW: Duration = Duration::from_secs(1);

pub fn is_bot(env: &mut Env, entity: &Entity) -> Result<bool, SdkError> {
    let bots = BOTS.lock();

    if bots.is_empty() {
        return Ok(false);
    }

    drop(bots);

    let id = entity.id(env)?;

    Ok(BOTS.lock().contains(&id))
}

options! {
    pub enum Detection {
        TabList = "Tab List",
        InvalidName = "Invalid Name",
        Matrix = "Matrix",
        ModelSize = "Model Size",
        EntityTeleports = "Entity Teleports",
        RelativeMove = "Relative Move",
        SpoofGround = "Spoof Ground",
    }
}

pub struct AntiBotFeature {
    detections: MultiChoice<Detection>,
    local_id: Option<i32>,
    window_start: Option<Instant>,
    teleports: HashMap<i32, u32>,
    relative_moves: HashMap<i32, u32>,
    teleport_bots: HashSet<i32>,
    relative_move_bots: HashSet<i32>,
    spoof_ground_bots: HashSet<i32>,
}

impl AntiBotFeature {
    pub fn new() -> Self {
        Self {
            detections: MultiChoice::new("detections", "Detections", &[Detection::InvalidName])
                .required()
                .description(
                    "Tab List: not in the tab list. Invalid Name: not a valid username. \
                     Matrix: tab profile without a skin. Model Size: a different size from you. \
                     Entity Teleports and Relative Move: 20 or more of those packets a second. \
                     Spoof Ground: on-ground state that doesn't match its height",
                ),
            local_id: None,
            window_start: None,
            teleports: HashMap::new(),
            relative_moves: HashMap::new(),
            teleport_bots: HashSet::new(),
            relative_move_bots: HashSet::new(),
            spoof_ground_bots: HashSet::new(),
        }
    }

    fn reset(&mut self) {
        self.local_id = None;
        self.window_start = None;
        self.teleports.clear();
        self.relative_moves.clear();
        self.teleport_bots.clear();
        self.relative_move_bots.clear();
        self.spoof_ground_bots.clear();
        BOTS.lock().clear();
    }

    fn count_packets(&mut self) {
        let now = Instant::now();
        let start = *self.window_start.get_or_insert(now);

        if now.saturating_duration_since(start) < PACKET_WINDOW {
            return;
        }

        flag_frequent(&self.teleports, &mut self.teleport_bots);
        flag_frequent(&self.relative_moves, &mut self.relative_move_bots);

        self.teleports.clear();
        self.relative_moves.clear();
        self.window_start = Some(now);
    }

    fn check_spoof_ground(&mut self, env: &mut Env, player: &Entity) -> Result<(), SdkError> {
        const STEP: f64 = 1.0 / 64.0;

        let y = player.position(env)?.y;
        let delta_y = y - player.previous_position(env)?.y;
        let claims_ground = player.on_ground(env)?;
        let height_on_ground = y % STEP == 0.0;
        let moved_off_grid = delta_y.abs() > 0.1 && delta_y % STEP != 0.0;

        if claims_ground != height_on_ground && moved_off_grid {
            self.spoof_ground_bots.insert(player.id(env)?);
        }

        Ok(())
    }

    fn is_flagged(
        &self,
        env: &mut Env,
        detections: &[Detection],
        player: &Entity,
        local_width: f32,
        tab: Option<&[TabEntry]>,
    ) -> Result<bool, SdkError> {
        let id = player.id(env)?;
        let name = player.name(env)?;

        for &detection in detections {
            let flagged = match detection {
                Detection::TabList => {
                    tab.is_some_and(|tab| !tab.iter().any(|entry| entry.name == name))
                }

                Detection::InvalidName => !is_valid_username(&name),
                Detection::Matrix => tab.is_some_and(|tab| {
                    tab.iter()
                        .any(|entry| entry.name == name && !entry.textured)
                }),
                Detection::ModelSize => (player.size(env)?.width - local_width).abs() > 1.0E-3,
                Detection::EntityTeleports => self.teleport_bots.contains(&id),
                Detection::RelativeMove => self.relative_move_bots.contains(&id),
                Detection::SpoofGround => self.spoof_ground_bots.contains(&id),
            };

            if flagged {
                return Ok(true);
            }
        }

        Ok(false)
    }
}

impl Feature for AntiBotFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "anti_bot",
            name: "Anti Bot",
            category: Category::Combat,
            description: "Stops combat features and ESP from targeting fake players",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.detections]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.reset();

        Ok(())
    }

    fn on_receive_packet(
        &mut self,
        _env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        match event.kind {
            InboundPacketKind::Join => self.reset(),

            InboundPacketKind::Movement { entity, teleport } => {
                if Some(entity) == self.local_id {
                    return Ok(());
                }

                let counts = if teleport {
                    &mut self.teleports
                } else {
                    &mut self.relative_moves
                };

                *counts.entry(entity).or_default() += 1;
            }

            _ => {}
        }

        Ok(())
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some((level, local)) = minecraft.world(env)? else {
            self.reset();
            return Ok(());
        };

        self.local_id = Some(local.id(env)?);
        self.count_packets();

        let detections = self.detections.selected();
        let tab = if detections.contains(&Detection::TabList)
            || detections.contains(&Detection::Matrix)
        {
            Some(minecraft.tab_list(env)?)
        } else {
            None
        };
        let local_width = local.size(env)?.width;
        let mut bots = Vec::new();

        for player in level.players(env)? {
            if player.is_same(env, &local)? {
                continue;
            }

            if detections.contains(&Detection::SpoofGround) {
                self.check_spoof_ground(env, &player)?;
            }

            if self.is_flagged(env, &detections, &player, local_width, tab.as_deref())? {
                bots.push(player.id(env)?);
            }
        }

        *BOTS.lock() = bots;

        Ok(())
    }
}

fn flag_frequent(counts: &HashMap<i32, u32>, flagged: &mut HashSet<i32>) {
    flagged.extend(
        counts
            .iter()
            .filter(|&(_, &count)| count >= PACKET_THRESHOLD)
            .map(|(&id, _)| id),
    );
}

fn is_valid_username(name: &str) -> bool {
    (3..=16).contains(&name.len())
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}
