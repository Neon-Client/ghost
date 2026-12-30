mod chat;
mod client;
mod entity;
mod network;
mod render;
mod world;

use chat::CHAT;
use client::CLIENT;
use entity::ENTITY;
use network::NETWORK;
use render::RENDER;
use world::WORLD;

pub(crate) const MOJANG: Mappings = Mappings {
    chat: CHAT,
    client: CLIENT,
    entity: ENTITY,
    network: NETWORK,
    render: RENDER,
    world: WORLD,
};

pub(crate) struct Mappings {
    pub(crate) chat: chat::ChatMappings,
    pub(crate) client: client::ClientMappings,
    pub(crate) entity: entity::EntityMappings,
    pub(crate) network: network::NetworkMappings,
    pub(crate) render: render::RenderMappings,
    pub(crate) world: world::WorldMappings,
}
