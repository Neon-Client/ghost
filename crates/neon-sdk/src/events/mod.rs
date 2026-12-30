use std::sync::Arc;

use jni::Env;
use neon_jvm::DetourError;
use parking_lot::{Mutex, RwLock};

use crate::SdkError;

mod advance_timer;
mod attack_entity;
mod attack_slowdown;
mod block_reach;
mod entity_reach;
mod game_tick;
mod inventory_move;
mod legacy_raytrace;
mod receive_packet;
mod send_chat_message;
mod send_packet;

pub use advance_timer::AdvanceTimer;
pub use attack_entity::{AttackEntity, AttackPhase};
pub use attack_slowdown::AttackSlowdown;
pub use block_reach::BlockReach;
pub use entity_reach::EntityReach;
pub use game_tick::GameTick;
pub use inventory_move::{InventoryMove, ScreenKind, dispatch_inventory_move, has_inventory_move};
pub use legacy_raytrace::{LegacyRaytrace, dispatch_legacy_raytrace};
pub use receive_packet::ReceivePacket;
pub use send_chat_message::SendChatMessage;
pub use send_packet::SendPacket;
pub(crate) use send_packet::releasing;

pub type HookResult = Result<(), DetourError>;

type Handler<E> = Arc<dyn for<'local> Fn(&mut Env<'local>, &mut E) -> HookResult + Send + Sync>;

pub trait Event: sealed::Subscribable {}

pub struct Registry<E> {
    installed: Mutex<bool>,
    handlers: RwLock<Vec<Handler<E>>>,
}

mod sealed {
    use jni::Env;
    use neon_jvm::{DetourResult, Invocation};

    use crate::{GameMethod, SdkError, events::Registry, game::hook};

    pub trait Subscribable: Sized + 'static {
        fn registry() -> &'static Registry<Self>;

        fn install(env: &mut Env) -> Result<(), SdkError>;
    }

    pub trait Hooked: Sized + 'static {
        const METHOD: GameMethod;

        fn registry() -> &'static Registry<Self>;

        fn detour<'local>(
            env: &mut Env<'local>,
            invocation: &mut Invocation<'local>,
        ) -> DetourResult<'local>;
    }

    impl<T: Hooked> Subscribable for T {
        fn registry() -> &'static Registry<Self> {
            <T as Hooked>::registry()
        }

        fn install(env: &mut Env) -> Result<(), SdkError> {
            hook(env, Self::METHOD, Self::detour)
        }
    }
}

impl<E> Registry<E> {
    fn clear(&self) {
        *self.installed.lock() = false;
        self.handlers.write().clear();
    }

    fn has_handlers(&self) -> bool {
        !self.handlers.read().is_empty()
    }

    const fn new() -> Self {
        Self {
            installed: Mutex::new(false),
            handlers: RwLock::new(Vec::new()),
        }
    }

    fn dispatch(
        &self,
        env: &mut Env,
        event: &mut E,
        is_cancelled: impl Fn(&E) -> bool,
    ) -> HookResult {
        let handlers = self.handlers.read().clone();

        for handler in handlers {
            handler(env, event)?;

            if is_cancelled(event) {
                break;
            }
        }

        Ok(())
    }
}

pub fn on<E, F>(env: &mut Env, handler: F) -> Result<(), SdkError>
where
    E: Event,
    F: for<'local> Fn(&mut Env<'local>, &mut E) -> HookResult + Send + Sync + 'static,
{
    let registry = E::registry();
    let mut installed = registry.installed.lock();

    registry.handlers.write().push(Arc::new(handler));

    if !*installed {
        if let Err(error) = E::install(env) {
            registry.handlers.write().pop();

            return Err(error);
        }

        *installed = true;
    }

    Ok(())
}

pub fn clear_handlers() {
    use sealed::Subscribable;

    <AdvanceTimer as Subscribable>::registry().clear();
    <AttackEntity as Subscribable>::registry().clear();
    <AttackSlowdown as Subscribable>::registry().clear();
    <BlockReach as Subscribable>::registry().clear();
    <EntityReach as Subscribable>::registry().clear();
    <GameTick as Subscribable>::registry().clear();
    <InventoryMove as Subscribable>::registry().clear();
    <LegacyRaytrace as Subscribable>::registry().clear();
    <ReceivePacket as Subscribable>::registry().clear();
    <SendChatMessage as Subscribable>::registry().clear();
    <SendPacket as Subscribable>::registry().clear();
}
