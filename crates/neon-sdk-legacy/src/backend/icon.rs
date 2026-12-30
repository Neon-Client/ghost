use std::collections::HashMap;

use jni::{
    Env, JValue,
    objects::{JObject, JValueOwned},
    refs::Global,
};
use neon_jvm::{Member, call_method, elements};
use neon_sdk::{IconFrame, ItemIcon, SdkError};

use super::{LegacyBackend, client::GuiItemRenderer};

const CELL: usize = 32;
const COLUMNS: usize = 16;
const SIZE: usize = CELL * COLUMNS;
const GL_DEPTH_TEST: i32 = 0x0B71;
const GL_MODELVIEW: i32 = 0x1700;
const GL_PROJECTION: i32 = 0x1701;
const GL_MATRIX_MODE: Member = Member::new("org.lwjgl.opengl.GL11", "glMatrixMode", "(I)V");
const GL_PUSH_MATRIX: Member = Member::new("org.lwjgl.opengl.GL11", "glPushMatrix", "()V");
const GL_POP_MATRIX: Member = Member::new("org.lwjgl.opengl.GL11", "glPopMatrix", "()V");
const GL_TRANSLATE: Member = Member::new("org.lwjgl.opengl.GL11", "glTranslatef", "(FFF)V");
const GL_ENABLE: Member = Member::new("org.lwjgl.opengl.GL11", "glEnable", "(I)V");
const GL_DISABLE: Member = Member::new("org.lwjgl.opengl.GL11", "glDisable", "(I)V");

struct SavedTarget {
    framebuffer: i32,
    viewport: [i32; 4],
    depth_test: bool,
}

impl LegacyBackend {
    pub(super) fn item_icons(
        &self,
        env: &mut Env,
        ids: &[String],
    ) -> Result<Vec<Option<ItemIcon>>, SdkError> {
        let mut icons = vec![None; ids.len()];

        if !self
            .classes
            .call_static(env, &self.mappings.framebuffer_enabled, &[])?
            .z()?
        {
            return Ok(icons);
        }

        env.with_local_frame(32, |env| {
            let stacks = self.item_stacks(env, ids)?;
            let minecraft = self.minecraft_local(env)?;
            let renderer = self.gui_item_renderer(env, &minecraft)?;
            let saved = self.save_target(env)?;
            let framebuffer = self.classes.new_object(
                env,
                &self.mappings.new_framebuffer,
                &[
                    JValue::Int(SIZE as i32),
                    JValue::Int(SIZE as i32),
                    JValue::Bool(true),
                ],
            )?;

            let drawn = self.draw_icons(env, &renderer, &framebuffer, &stacks, &mut icons);
            let restored = self.restore_target(env, &framebuffer, &saved);

            drawn?;
            restored?;

            Ok(icons)
        })
    }

    fn item_stacks(
        &self,
        env: &mut Env,
        ids: &[String],
    ) -> Result<Vec<(usize, Global<JObject<'static>>)>, SdkError> {
        let wanted: HashMap<&str, usize> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| (id.as_str(), index))
            .collect();

        env.with_local_frame(8, |env| {
            let registry = self
                .classes
                .static_field(env, &self.mappings.item_registry)?
                .l()?;
            let mut stacks = Vec::new();

            for item in elements(env, &registry)? {
                let id = self.registry_id(env, &registry, &item)?;

                let Some(&index) = wanted.get(id.as_str()) else {
                    continue;
                };

                let stack = self.classes.new_object(
                    env,
                    &self.mappings.new_item_stack,
                    &[JValue::Object(&item)],
                )?;

                stacks.push((index, env.new_global_ref(&stack)?));
                env.delete_local_ref(stack);
            }

            Ok(stacks)
        })
    }

    fn draw_icons(
        &self,
        env: &mut Env,
        renderer: &GuiItemRenderer,
        framebuffer: &JObject,
        stacks: &[(usize, Global<JObject<'static>>)],
        icons: &mut [Option<ItemIcon>],
    ) -> Result<(), SdkError> {
        const GL_LOAD_IDENTITY: Member =
            Member::new("org.lwjgl.opengl.GL11", "glLoadIdentity", "()V");
        const GL_ORTHO: Member = Member::new("org.lwjgl.opengl.GL11", "glOrtho", "(DDDDDD)V");

        let units = (SIZE / 2) as f64;

        call_method(
            env,
            framebuffer,
            &self.mappings.framebuffer_color,
            &[
                JValue::Float(0.0),
                JValue::Float(0.0),
                JValue::Float(0.0),
                JValue::Float(0.0),
            ],
        )?;

        self.gl(env, &GL_MATRIX_MODE, &[JValue::Int(GL_PROJECTION)])?;
        self.gl(env, &GL_PUSH_MATRIX, &[])?;
        self.gl(env, &GL_LOAD_IDENTITY, &[])?;
        self.gl(
            env,
            &GL_ORTHO,
            &[
                JValue::Double(0.0),
                JValue::Double(units),
                JValue::Double(units),
                JValue::Double(0.0),
                JValue::Double(1000.0),
                JValue::Double(3000.0),
            ],
        )?;
        self.gl(env, &GL_MATRIX_MODE, &[JValue::Int(GL_MODELVIEW)])?;
        self.gl(env, &GL_PUSH_MATRIX, &[])?;
        self.gl(env, &GL_LOAD_IDENTITY, &[])?;
        self.gl(
            env,
            &GL_TRANSLATE,
            &[
                JValue::Float(0.0),
                JValue::Float(0.0),
                JValue::Float(-2000.0),
            ],
        )?;
        self.gl(env, &GL_ENABLE, &[JValue::Int(GL_DEPTH_TEST)])?;
        self.classes
            .call_static(env, &self.mappings.enable_gui_item_lighting, &[])?;

        let drawn = self.draw_batches(env, renderer, framebuffer, stacks, icons);

        let _ = self
            .classes
            .call_static(env, &self.mappings.disable_item_lighting, &[]);
        let _ = self.gl(env, &GL_MATRIX_MODE, &[JValue::Int(GL_PROJECTION)]);
        let _ = self.gl(env, &GL_POP_MATRIX, &[]);
        let _ = self.gl(env, &GL_MATRIX_MODE, &[JValue::Int(GL_MODELVIEW)]);
        let _ = self.gl(env, &GL_POP_MATRIX, &[]);

        drawn
    }

    fn draw_batches(
        &self,
        env: &mut Env,
        renderer: &GuiItemRenderer,
        framebuffer: &JObject,
        stacks: &[(usize, Global<JObject<'static>>)],
        icons: &mut [Option<ItemIcon>],
    ) -> Result<(), SdkError> {
        const GL_READ_PIXELS: Member = Member::new(
            "org.lwjgl.opengl.GL11",
            "glReadPixels",
            "(IIIIIILjava/nio/ByteBuffer;)V",
        );

        let mut pixels = vec![0u8; SIZE * SIZE * 4];

        let buffer = unsafe { env.new_direct_byte_buffer(pixels.as_mut_ptr(), pixels.len())? };

        for batch in stacks.chunks(COLUMNS * COLUMNS) {
            call_method(env, framebuffer, &self.mappings.framebuffer_clear, &[])?;
            call_method(
                env,
                framebuffer,
                &self.mappings.framebuffer_bind,
                &[JValue::Bool(true)],
            )?;

            for (slot, (_, stack)) in batch.iter().enumerate() {
                self.gl(env, &GL_PUSH_MATRIX, &[])?;
                self.gl(
                    env,
                    &GL_TRANSLATE,
                    &[
                        JValue::Float((slot % COLUMNS * 16) as f32),
                        JValue::Float((slot / COLUMNS * 16) as f32),
                        JValue::Float(0.0),
                    ],
                )?;

                let _ = self.render_gui_item(env, renderer, stack);

                self.gl(env, &GL_POP_MATRIX, &[])?;
            }

            self.gl(
                env,
                &GL_READ_PIXELS,
                &[
                    JValue::Int(0),
                    JValue::Int(0),
                    JValue::Int(SIZE as i32),
                    JValue::Int(SIZE as i32),
                    JValue::Int(0x1908),
                    JValue::Int(0x1401),
                    JValue::Object(&buffer),
                ],
            )?;

            for (slot, (index, _)) in batch.iter().enumerate() {
                icons[*index] = cell_icon(&pixels, slot);
            }
        }

        Ok(())
    }

    fn save_target(&self, env: &mut Env) -> Result<SavedTarget, SdkError> {
        const GL_GET_INTEGER: Member = Member::new("org.lwjgl.opengl.GL11", "glGetInteger", "(I)I");
        const GL_GET_INTEGERS: Member = Member::new(
            "org.lwjgl.opengl.GL11",
            "glGetInteger",
            "(ILjava/nio/IntBuffer;)V",
        );
        const GL_IS_ENABLED: Member = Member::new("org.lwjgl.opengl.GL11", "glIsEnabled", "(I)Z");
        const CREATE_INT_BUFFER: Member = Member::new(
            "org.lwjgl.BufferUtils",
            "createIntBuffer",
            "(I)Ljava/nio/IntBuffer;",
        );
        const INT_BUFFER_GET: Member = Member::new("java.nio.IntBuffer", "get", "(I)I");

        env.with_local_frame(4, |env| {
            let framebuffer = self.gl(env, &GL_GET_INTEGER, &[JValue::Int(0x8CA6)])?.i()?;
            let values =
                self.classes
                    .call_static_object(env, &CREATE_INT_BUFFER, &[JValue::Int(16)])?;

            self.gl(
                env,
                &GL_GET_INTEGERS,
                &[JValue::Int(0x0BA2), JValue::Object(&values)],
            )?;

            let mut viewport = [0; 4];

            for (index, value) in viewport.iter_mut().enumerate() {
                *value = call_method(env, &values, &INT_BUFFER_GET, &[JValue::Int(index as i32)])?
                    .i()?;
            }

            Ok(SavedTarget {
                framebuffer,
                viewport,
                depth_test: self
                    .gl(env, &GL_IS_ENABLED, &[JValue::Int(GL_DEPTH_TEST)])?
                    .z()?,
            })
        })
    }

    fn restore_target(
        &self,
        env: &mut Env,
        framebuffer: &JObject,
        saved: &SavedTarget,
    ) -> Result<(), SdkError> {
        const GL_BIND_FRAMEBUFFER: Member =
            Member::new("org.lwjgl.opengl.GL30", "glBindFramebuffer", "(II)V");
        const GL_VIEWPORT: Member = Member::new("org.lwjgl.opengl.GL11", "glViewport", "(IIII)V");

        let deleted = call_method(env, framebuffer, &self.mappings.framebuffer_delete, &[]);
        let [x, y, width, height] = saved.viewport;

        self.gl(
            env,
            &GL_BIND_FRAMEBUFFER,
            &[JValue::Int(0x8D40), JValue::Int(saved.framebuffer)],
        )?;
        self.gl(
            env,
            &GL_VIEWPORT,
            &[
                JValue::Int(x),
                JValue::Int(y),
                JValue::Int(width),
                JValue::Int(height),
            ],
        )?;

        if !saved.depth_test {
            self.gl(env, &GL_DISABLE, &[JValue::Int(GL_DEPTH_TEST)])?;
        }

        deleted?;

        Ok(())
    }

    fn gl<'local>(
        &self,
        env: &mut Env<'local>,
        member: &Member,
        arguments: &[JValue],
    ) -> Result<JValueOwned<'local>, SdkError> {
        Ok(self.classes.call_static(env, member, arguments)?)
    }
}

fn cell_icon(pixels: &[u8], slot: usize) -> Option<ItemIcon> {
    let left = slot % COLUMNS * CELL;
    let top = slot / COLUMNS * CELL;

    let cell: Vec<u32> = (0..CELL)
        .flat_map(|y| {
            let row = SIZE - 1 - (top + y);

            (0..CELL).map(move |x| {
                let start = (row * SIZE + left + x) * 4;
                let [red, green, blue, alpha] = [
                    pixels[start],
                    pixels[start + 1],
                    pixels[start + 2],
                    pixels[start + 3],
                ];

                u32::from_be_bytes([alpha, red, green, blue])
            })
        })
        .collect();

    cell.iter().any(|pixel| pixel >> 24 != 0).then(|| ItemIcon {
        width: CELL as u32,
        height: CELL as u32,
        frames: vec![cell],
        sequence: vec![IconFrame { frame: 0, ticks: 1 }],
    })
}
