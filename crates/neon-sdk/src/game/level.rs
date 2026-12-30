use jni::Env;

use super::{Chunk, Entity, ItemStack};
use crate::{Aabb, Block, BlockPos, BlockState, Handle, SdkError, Vec3, backend};

pub struct Level(Handle);

impl Level {
    pub(super) fn new(handle: Handle) -> Self {
        Self(handle)
    }

    pub(super) fn handle(&self) -> &Handle {
        &self.0
    }

    pub fn entities(&self, env: &mut Env) -> Result<Vec<Entity>, SdkError> {
        let entities = backend()?.level_entities(env, &self.0)?;

        Ok(entities.into_iter().map(Entity::new).collect())
    }

    pub fn players(&self, env: &mut Env) -> Result<Vec<Entity>, SdkError> {
        let players = backend()?.level_players(env, &self.0)?;

        Ok(players.into_iter().map(Entity::new).collect())
    }

    pub fn entity(&self, env: &mut Env, id: i32) -> Result<Option<Entity>, SdkError> {
        Ok(backend()?.level_entity(env, &self.0, id)?.map(Entity::new))
    }

    pub fn collisions(
        &self,
        env: &mut Env,
        entity: &Entity,
        area: Aabb,
    ) -> Result<Vec<Aabb>, SdkError> {
        backend()?.level_collisions(env, &self.0, entity.handle(), area)
    }

    pub fn friction(&self, env: &mut Env, position: Vec3) -> Result<f32, SdkError> {
        backend()?.level_friction(env, &self.0, position)
    }

    pub fn clip_blocks(
        &self,
        env: &mut Env,
        entity: &Entity,
        from: Vec3,
        to: Vec3,
    ) -> Result<Option<Vec3>, SdkError> {
        backend()?.level_clip_blocks(env, &self.0, entity.handle(), from, to)
    }

    pub fn is_liquid(&self, env: &mut Env, position: Vec3) -> Result<bool, SdkError> {
        backend()?.level_is_liquid(env, &self.0, position)
    }

    pub fn block_hardness(&self, env: &mut Env, position: BlockPos) -> Result<f32, SdkError> {
        backend()?.level_block_hardness(env, &self.0, position)
    }

    pub fn chunks(&self, env: &mut Env) -> Result<Vec<Chunk>, SdkError> {
        let chunks = backend()?.level_chunks(env, &self.0)?;

        Ok(chunks.into_iter().map(Chunk::new).collect())
    }

    pub fn block_state(&self, env: &mut Env, position: BlockPos) -> Result<BlockState, SdkError> {
        backend()?.level_block_state(env, &self.0, position)
    }

    pub fn block(&self, env: &mut Env, state: BlockState) -> Result<Block, SdkError> {
        backend()?.block(env, state)
    }

    pub fn block_item(&self, env: &mut Env, state: BlockState) -> Result<ItemStack, SdkError> {
        backend()?.block_item(env, state).map(ItemStack::new)
    }

    pub fn duplicate(&self, env: &mut Env) -> Result<Self, SdkError> {
        Ok(Self(
            env.new_global_ref(&self.0)
                .map_err(neon_jvm::JvmError::from)?,
        ))
    }

    pub fn is_same(&self, env: &mut Env, other: &Level) -> Result<bool, SdkError> {
        Ok(env
            .is_same_object(&self.0, &other.0)
            .map_err(neon_jvm::JvmError::from)?)
    }
}
