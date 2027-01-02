use jni::Env;
use neon_jvm::{GameClasses, JvmError, Member, Outcome, Value};
use neon_sdk::{has_entity_highlights, has_visible_blocks};

use crate::{highlight::is_highlighted, hooks::is_visible, mappings::Mappings};

const INSTANCING_CLASS: &str = "dev.rdh.argentum.impl.render.entity.instancing.EntityInstancing";
const CAPTURE_METHODS: [Member; 2] = [
    Member::new(
        INSTANCING_CLASS,
        "beginEntity",
        "(Lnet/minecraft/unmapped/C_42232651;Lnet/minecraft/unmapped/C_36076665;Lnet/minecraft/unmapped/C_22168528;ZIFFFFF)Ldev/rdh/argentum/impl/render/entity/instancing/EntityCapture;",
    ),
    Member::new(
        INSTANCING_CLASS,
        "beginItemEntity",
        "(Lnet/minecraft/unmapped/C_06774341;Lnet/minecraft/unmapped/C_41102159;I)Ldev/rdh/argentum/impl/render/entity/instancing/EntityCapture;",
    ),
];

const BLOCK_METHODS: [Member; 2] = [
    Member::new(
        "dev.rdh.argentum.impl.render.terrain.compile.pipeline.FastBlockRenderer",
        "render",
        "(Lnet/minecraft/unmapped/C_15815210;Lnet/minecraft/unmapped/C_32594356;Ldev/rdh/argentum/impl/world/cloned/ChunkRenderContext;Lnet/minecraft/unmapped/C_77523700;Lorg/embeddedt/embeddium/impl/render/chunk/compile/ChunkBuildBuffers;Ldev/rdh/argentum/impl/render/terrain/compile/PrimitiveBuiltRenderSectionData;)V",
    ),
    Member::new(
        "dev.rdh.argentum.impl.render.terrain.compile.ArgentumChunkBuildContext",
        "renderFluid",
        "(Lnet/minecraft/unmapped/C_15815210;Lnet/minecraft/unmapped/C_32594356;Ldev/rdh/argentum/impl/world/cloned/ChunkRenderContext;Lnet/minecraft/unmapped/C_77523700;)V",
    ),
];
const OCCLUSION_METHODS: [Member; 2] = [
    Member::new(
        "dev.rdh.argentum.impl.render.terrain.compile.pipeline.FastBlockRenderer",
        "isHiddenByNeighbor",
        "(Lnet/minecraft/unmapped/C_41102159;Lnet/minecraft/unmapped/C_32594356;Ldev/rdh/argentum/impl/world/cloned/ChunkRenderContext;Lnet/minecraft/unmapped/C_28786548;)Z",
    ),
    Member::new(
        "org.embeddedt.embeddium.impl.render.chunk.occlusion.SectionVisibilityBuilder",
        "markOpaque",
        "(III)V",
    ),
];

pub(crate) fn install_block_filter(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), JvmError> {
    if !classes.exists(env, BLOCK_METHODS[0].class)? {
        return Ok(());
    }

    for render in &BLOCK_METHODS {
        let _ = neon_jvm::hook_guarded(
            env,
            classes,
            render,
            has_visible_blocks,
            move |env, invocation| {
                let Some(Value::Object(state)) = invocation.arguments().first() else {
                    return Ok(Outcome::Proceed);
                };

                Ok(if is_visible(env, mappings, state, true)? {
                    Outcome::Proceed
                } else {
                    Outcome::Cancel
                })
            },
        );
    }

    for occlude in &OCCLUSION_METHODS {
        let _ = neon_jvm::hook_guarded(env, classes, occlude, has_visible_blocks, |_, _| {
            Ok(Outcome::Cancel)
        });
    }

    Ok(())
}

pub(crate) fn flush_gui_items(env: &mut Env, classes: &GameClasses) -> Result<(), JvmError> {
    const FLUSH: Member = Member::new(
        "dev.rdh.argentum.impl.render.gui.hud.item.GuiItemIcons",
        "flush",
        "()V",
    );

    if classes.exists(env, FLUSH.class)? {
        classes.call_static(env, &FLUSH, &[])?;
    }

    Ok(())
}

pub(crate) fn render_highlighted_entities_immediately(
    env: &mut Env,
    classes: &GameClasses,
    get_entity_id: &'static Member,
) -> Result<(), JvmError> {
    if !classes.exists(env, INSTANCING_CLASS)? {
        return Ok(());
    }

    for capture in &CAPTURE_METHODS {
        let _ = neon_jvm::hook_guarded(
            env,
            classes,
            capture,
            has_entity_highlights,
            move |env, invocation| {
                Ok(if is_highlighted(env, invocation, get_entity_id)? {
                    Outcome::Cancel
                } else {
                    Outcome::Proceed
                })
            },
        );
    }

    Ok(())
}

pub(crate) fn keep_highlighted_entities_visible(
    env: &mut Env,
    classes: &GameClasses,
    get_entity_id: &'static Member,
) -> Result<(), JvmError> {
    const IS_ENTITY_VISIBLE: Member = Member::new(
        "dev.rdh.argentum.impl.render.terrain.ArgentumWorldRenderer",
        "isEntityVisible",
        "(Lnet/minecraft/unmapped/C_42232651;)Z",
    );

    if !classes.exists(env, IS_ENTITY_VISIBLE.class)? {
        return Ok(());
    }

    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &IS_ENTITY_VISIBLE,
        has_entity_highlights,
        move |env, invocation| {
            Ok(if is_highlighted(env, invocation, get_entity_id)? {
                Outcome::Return(Value::Boolean(true))
            } else {
                Outcome::Proceed
            })
        },
    );

    Ok(())
}
