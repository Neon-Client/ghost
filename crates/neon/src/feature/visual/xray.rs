use std::collections::{HashMap, HashSet};

use jni::Env;
use neon_sdk::{
    AmbientOcclusion, BlockState, Level, Minecraft, SdkError, clear_visible_blocks,
    set_full_bright, set_visible_blocks,
};

use crate::{
    feature::{Category, Feature, ItemSelector, Listed, Metadata},
    settings,
};

struct Session {
    ambient_occlusion: AmbientOcclusion,
    level: Level,
    revision: Option<u32>,
}

pub struct XRayFeature {
    blocks: ItemSelector,
    session: Option<Session>,
    block_states: HashMap<String, Vec<BlockState>>,
}

impl XRayFeature {
    pub fn new() -> Self {
        let defaults = vec![
            "minecraft:diamond_ore",
            "minecraft:diamond_block",
            "minecraft:deepslate_diamond_ore",
            "minecraft:emerald_ore",
            "minecraft:emerald_block",
            "minecraft:deepslate_emerald_ore",
            "minecraft:gold_ore",
            "minecraft:gold_block",
            "minecraft:deepslate_gold_ore",
            "minecraft:raw_gold_block",
            "minecraft:nether_gold_ore",
            "minecraft:iron_ore",
            "minecraft:iron_block",
            "minecraft:deepslate_iron_ore",
            "minecraft:raw_iron_block",
            "minecraft:lapis_ore",
            "minecraft:lapis_block",
            "minecraft:deepslate_lapis_ore",
            "minecraft:redstone_ore",
            "minecraft:redstone_block",
            "minecraft:deepslate_redstone_ore",
            "minecraft:coal_ore",
            "minecraft:coal_block",
            "minecraft:deepslate_coal_ore",
            "minecraft:ancient_debris",
            "minecraft:netherite_block",
            "minecraft:deepslate_copper_ore",
        ];

        Self {
            blocks: ItemSelector::new("block_selector_v2", "Block Selector", defaults)
                .filter(|item| item.places_block),
            session: None,
            block_states: HashMap::new(),
        }
    }

    fn update_filter(&mut self, env: &mut Env, minecraft: &Minecraft) -> Result<(), SdkError> {
        let revision = self.blocks.revision();

        if self
            .session
            .as_ref()
            .is_some_and(|session| session.revision == Some(revision))
        {
            return Ok(());
        }

        let mut visible = HashSet::new();

        for id in self.blocks.selected() {
            if !self.block_states.contains_key(&id) {
                let states = minecraft.item_block_states(env, &id)?;

                self.block_states.insert(id.clone(), states);
            }

            visible.extend(&self.block_states[&id]);
        }

        set_visible_blocks(visible);
        set_full_bright(true);
        minecraft.reload_chunks(env)?;

        if let Some(session) = &mut self.session {
            session.revision = Some(revision);
        }

        Ok(())
    }
}

impl Feature for XRayFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "xray",
            name: "XRay",
            category: Category::Visual,
            description: "See ores and other blocks in the world",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.blocks]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let Some((level, _)) = minecraft.world(env)? else {
            return Ok(());
        };

        match &mut self.session {
            None => {
                let ambient_occlusion = minecraft.ambient_occlusion(env)?;

                minecraft.set_ambient_occlusion(env, AmbientOcclusion::Off)?;
                self.session = Some(Session {
                    ambient_occlusion,
                    level: level.duplicate(env)?,
                    revision: None,
                });
            }

            Some(session) if !session.level.is_same(env, &level)? => {
                session.level = level.duplicate(env)?;
                session.revision = None;
            }

            Some(_) => {}
        }

        self.update_filter(env, &minecraft)
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        clear_visible_blocks();
        set_full_bright(false);

        let Some(session) = self.session.take() else {
            return Ok(());
        };

        let minecraft = Minecraft::get(env)?;

        minecraft.set_ambient_occlusion(env, session.ambient_occlusion)?;
        minecraft.reload_chunks(env)
    }
}
