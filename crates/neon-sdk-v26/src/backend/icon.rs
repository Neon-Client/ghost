use std::collections::HashMap;

use jni::{
    Env, JValue,
    objects::{JIntArray, JObject, JObjectArray},
};
use neon_jvm::{
    call_bool, call_float, call_method, call_object, call_string, elements, field_bool, field_int,
    field_object, ints,
};
use neon_sdk::{GameVersion, ItemIcon, SdkError};

use super::{ModernBackend, block::block_icon};
use crate::mappings::MOJANG;

const RESOLUTION: usize = 64;
const SIZE: usize = 32;

struct Texture {
    width: usize,
    height: usize,
    stride: usize,
    pixels: Vec<u32>,
    u: [f32; 2],
    v: [f32; 2],
}

struct Vertex {
    position: [f32; 3],
    uv: [f32; 2],
}

struct Face {
    vertices: [Vertex; 4],
    texture: String,
    color: [f32; 3],
}

struct Pose {
    local: [f32; 16],
    translation: [f32; 3],
    rotation: [f32; 3],
    scale: [f32; 3],
}

struct IconSources<'local> {
    resolver: JObject<'local>,
    context: JObject<'local>,
    level: JObject<'local>,
    models: JObject<'local>,
}

impl Pose {
    fn apply(&self, point: [f32; 3]) -> [f32; 3] {
        let m = &self.local;
        let [x, y, z] = point;

        let local = [
            m[0] * x + m[4] * y + m[8] * z + m[12] - 0.5,
            m[1] * x + m[5] * y + m[9] * z + m[13] - 0.5,
            m[2] * x + m[6] * y + m[10] * z + m[14] - 0.5,
        ];
        let scaled = [
            local[0] * self.scale[0],
            local[1] * self.scale[1],
            local[2] * self.scale[2],
        ];
        let rotated = rotate_x(
            rotate_y(rotate_z(scaled, self.rotation[2]), self.rotation[1]),
            self.rotation[0],
        );

        [
            rotated[0] + self.translation[0],
            rotated[1] + self.translation[1],
            rotated[2] + self.translation[2],
        ]
    }
}

impl ModernBackend {
    pub(super) fn item_icons(
        &self,
        env: &mut Env,
        ids: &[String],
    ) -> Result<Vec<Option<ItemIcon>>, SdkError> {
        env.with_local_frame(16, |env| {
            let minecraft = self.minecraft_local(env)?;
            let resolver = call_object(env, &minecraft, &MOJANG.render.item_model_resolver)?;
            let level = field_object(env, &minecraft, &MOJANG.client.level)?;
            let manager = call_object(env, &minecraft, &MOJANG.render.model_manager)?;
            let models = call_object(env, &manager, &MOJANG.render.block_state_models)?;
            let context = self
                .classes
                .static_field(env, &MOJANG.render.gui_display_context)?
                .l()?;

            let sources = IconSources {
                resolver,
                context,
                level,
                models,
            };
            let mut textures = HashMap::new();
            let mut icons = Vec::with_capacity(ids.len());

            for id in ids {
                let icon = env
                    .with_local_frame(32, |env| self.item_icon(env, id, &sources, &mut textures))
                    .unwrap_or_default();

                icons.push(icon);
            }

            Ok(icons)
        })
    }

    fn item_icon(
        &self,
        env: &mut Env,
        id: &str,
        sources: &IconSources,
        textures: &mut HashMap<String, Option<Texture>>,
    ) -> Result<Option<ItemIcon>, SdkError> {
        let item = self.item_by_id(env, id)?;

        if item.is_null() {
            return Ok(None);
        }

        let stack = self.classes.new_object(
            env,
            &MOJANG.world.new_block_stack,
            &[JValue::Object(&item)],
        )?;
        let state = self
            .classes
            .new_object(env, &MOJANG.render.new_item_render_state, &[])?;

        call_method(
            env,
            &sources.resolver,
            &MOJANG.render.update_top_item,
            &[
                JValue::Object(&state),
                JValue::Object(&stack),
                JValue::Object(&sources.context),
                JValue::Object(&sources.level),
                JValue::Object(&JObject::null()),
                JValue::Int(0),
            ],
        )?;

        let faces = item_faces(env, self.version, &state, textures)?;

        if let Some(icon) = rasterize(&faces, textures) {
            return Ok(Some(icon));
        }

        if sources.models.is_null()
            || !self
                .classes
                .is_instance(env, &item, MOJANG.world.block_item_class)?
        {
            return Ok(None);
        }

        block_icon(env, &sources.models, &item)
    }
}

fn item_faces(
    env: &mut Env,
    version: GameVersion,
    state: &JObject,
    textures: &mut HashMap<String, Option<Texture>>,
) -> Result<Vec<Face>, SdkError> {
    let count = field_int(env, state, &MOJANG.render.render_state_layer_count)?;
    let layers = field_object(env, state, &MOJANG.render.render_state_layers)?;
    let layers = env.cast_local::<JObjectArray>(layers)?;
    let mut faces = Vec::new();

    for index in 0..count.max(0) as usize {
        let layer = layers.get_element(env, index)?;

        env.with_local_frame(16, |env| {
            layer_faces(env, version, &layer, textures, &mut faces)
        })?;
    }

    Ok(faces)
}

fn layer_faces(
    env: &mut Env,
    version: GameVersion,
    layer: &JObject,
    textures: &mut HashMap<String, Option<Texture>>,
    faces: &mut Vec<Face>,
) -> Result<(), SdkError> {
    let member = match version {
        GameVersion::V26_2 => &MOJANG.render.layer_quads_26_2,
        _ => &MOJANG.render.layer_quads,
    };
    let quads = field_object(env, layer, member)?;

    if quads.is_null() {
        return Ok(());
    }

    let block_light = field_bool(env, layer, &MOJANG.render.layer_block_light)?;
    let pose = layer_pose(env, layer)?;
    let tint_list = field_object(env, layer, &MOJANG.render.layer_tints)?;
    let tints = if tint_list.is_null() {
        Vec::new()
    } else {
        let array = call_object(env, &tint_list, &MOJANG.network.to_int_array)?;

        ints(env, array)?
    };
    let quads = match version {
        GameVersion::V26_2 => quads,
        _ => call_object(env, &quads, &MOJANG.render.quads_all)?,
    };

    for quad in elements(env, &quads)? {
        let face = env.with_local_frame(16, |env| {
            quad_face(env, &quad, &pose, &tints, block_light, textures)
        })?;

        faces.extend(face);
    }

    Ok(())
}

fn layer_pose(env: &mut Env, layer: &JObject) -> Result<Pose, SdkError> {
    let local = field_object(env, layer, &MOJANG.render.layer_local)?;
    let transform = field_object(env, layer, &MOJANG.render.layer_transform)?;
    let mut pose = Pose {
        local: [
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        translation: [0.0; 3],
        rotation: [0.0; 3],
        scale: [1.0; 3],
    };

    if !local.is_null() {
        let values = env.new_float_array(16)?;

        call_method(
            env,
            &local,
            &MOJANG.render.matrix_values,
            &[JValue::Object(&values)],
        )?;
        values.get_region(env, 0, &mut pose.local)?;
    }

    if !transform.is_null() {
        pose.translation = vector(env, &transform, &MOJANG.render.transform_translation)?;
        pose.rotation =
            vector(env, &transform, &MOJANG.render.transform_rotation)?.map(f32::to_radians);
        pose.scale = vector(env, &transform, &MOJANG.render.transform_scale)?;
    }

    Ok(pose)
}

fn quad_face(
    env: &mut Env,
    quad: &JObject,
    pose: &Pose,
    tints: &[i32],
    block_light: bool,
    textures: &mut HashMap<String, Option<Texture>>,
) -> Result<Option<Face>, SdkError> {
    let material = call_object(env, quad, &MOJANG.render.quad_material)?;
    let sprite = call_object(env, &material, &MOJANG.render.material_info_sprite)?;

    if sprite.is_null() {
        return Ok(None);
    }

    let tint_index = call_method(env, &material, &MOJANG.render.material_info_tint, &[])?.i()?;
    let contents = call_object(env, &sprite, &MOJANG.render.sprite_contents)?;
    let name = call_object(env, &contents, &MOJANG.render.contents_name)?;
    let key = call_string(env, &name, &MOJANG.world.identifier_to_string)?.unwrap_or_default();

    if !textures.contains_key(&key) {
        let texture = sprite_texture(env, &sprite, &contents)?;

        textures.insert(key.clone(), texture);
    }

    let Some(texture) = textures.get(&key).and_then(Option::as_ref) else {
        return Ok(None);
    };
    let mut vertices = Vec::with_capacity(4);

    for corner in 0..4 {
        let position = call_method(
            env,
            quad,
            &MOJANG.render.quad_position,
            &[JValue::Int(corner)],
        )?
        .l()?;
        let position = [
            call_float(env, &position, &MOJANG.render.vector_x)?,
            call_float(env, &position, &MOJANG.render.vector_y)?,
            call_float(env, &position, &MOJANG.render.vector_z)?,
        ];
        let packed = call_method(env, quad, &MOJANG.render.quad_uv, &[JValue::Int(corner)])?.j()?;
        let u = f32::from_bits((packed >> 32) as u32);
        let v = f32::from_bits(packed as u32);

        vertices.push(Vertex {
            position: pose.apply(position),
            uv: [
                (u - texture.u[0]) / (texture.u[1] - texture.u[0]),
                (v - texture.v[0]) / (texture.v[1] - texture.v[0]),
            ],
        });
    }

    let Ok(vertices) = <[Vertex; 4]>::try_from(vertices) else {
        return Ok(None);
    };
    let tint = usize::try_from(tint_index)
        .ok()
        .and_then(|index| tints.get(index))
        .map_or([1.0; 3], |&color| {
            [
                ((color >> 16) & 0xFF) as f32 / 255.0,
                ((color >> 8) & 0xFF) as f32 / 255.0,
                (color & 0xFF) as f32 / 255.0,
            ]
        });
    let shade = if block_light {
        let normal = normal(&vertices);

        (0.8 + 0.23 * normal[1] - 0.14 * normal[0]).clamp(0.0, 1.0)
    } else {
        1.0
    };

    Ok(Some(Face {
        vertices,
        texture: key,
        color: tint.map(|channel| channel * shade),
    }))
}

fn sprite_texture(
    env: &mut Env,
    sprite: &JObject,
    contents: &JObject,
) -> Result<Option<Texture>, SdkError> {
    let image = field_object(env, contents, &MOJANG.render.contents_image)?;

    if image.is_null() || call_bool(env, &image, &MOJANG.render.image_closed)? {
        return Ok(None);
    }

    let width = call_method(env, contents, &MOJANG.render.contents_width, &[])?.i()?;
    let height = call_method(env, contents, &MOJANG.render.contents_height, &[])?.i()?;
    let stride = call_method(env, &image, &MOJANG.render.image_width, &[])?.i()?;
    let pixels = call_object(env, &image, &MOJANG.render.image_pixels)?;
    let pixels = env.cast_local::<JIntArray>(pixels)?;
    let mut buffer = vec![0; pixels.len(env)?];

    pixels.get_region(env, 0, &mut buffer)?;

    if width <= 0 || height <= 0 || stride < width {
        return Ok(None);
    }

    Ok(Some(Texture {
        width: width as usize,
        height: height as usize,
        stride: stride as usize,
        pixels: buffer.into_iter().map(|pixel| pixel as u32).collect(),
        u: [
            call_float(env, sprite, &MOJANG.render.sprite_u0)?,
            call_float(env, sprite, &MOJANG.render.sprite_u1)?,
        ],
        v: [
            call_float(env, sprite, &MOJANG.render.sprite_v0)?,
            call_float(env, sprite, &MOJANG.render.sprite_v1)?,
        ],
    }))
}

fn vector(
    env: &mut Env,
    object: &JObject,
    member: &neon_jvm::Member,
) -> Result<[f32; 3], SdkError> {
    let vector = call_object(env, object, member)?;

    Ok([
        call_float(env, &vector, &MOJANG.render.vector_x)?,
        call_float(env, &vector, &MOJANG.render.vector_y)?,
        call_float(env, &vector, &MOJANG.render.vector_z)?,
    ])
}

fn rotate_x([x, y, z]: [f32; 3], angle: f32) -> [f32; 3] {
    let (sin, cos) = angle.sin_cos();

    [x, y * cos - z * sin, y * sin + z * cos]
}

fn rotate_y([x, y, z]: [f32; 3], angle: f32) -> [f32; 3] {
    let (sin, cos) = angle.sin_cos();

    [x * cos + z * sin, y, -x * sin + z * cos]
}

fn rotate_z([x, y, z]: [f32; 3], angle: f32) -> [f32; 3] {
    let (sin, cos) = angle.sin_cos();

    [x * cos - y * sin, x * sin + y * cos, z]
}

fn normal(vertices: &[Vertex; 4]) -> [f32; 3] {
    let [a, b, c, d] = vertices.each_ref().map(|vertex| vertex.position);

    let first = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let second = [d[0] - b[0], d[1] - b[1], d[2] - b[2]];

    let cross = [
        first[1] * second[2] - first[2] * second[1],
        first[2] * second[0] - first[0] * second[2],
        first[0] * second[1] - first[1] * second[0],
    ];
    let length = cross.iter().map(|value| value * value).sum::<f32>().sqrt();

    if length <= f32::EPSILON {
        return [0.0, 0.0, 1.0];
    }

    cross.map(|value| value / length)
}

fn rasterize(faces: &[Face], textures: &HashMap<String, Option<Texture>>) -> Option<ItemIcon> {
    let mut color = vec![[0.0f32; 4]; RESOLUTION * RESOLUTION];
    let mut depth = vec![f32::NEG_INFINITY; RESOLUTION * RESOLUTION];

    for face in faces {
        let Some(Some(texture)) = textures.get(&face.texture) else {
            continue;
        };

        for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
            let triangle = [&face.vertices[a], &face.vertices[b], &face.vertices[c]];

            draw_triangle(triangle, face.color, texture, &mut color, &mut depth);
        }
    }

    let mut pixels = vec![0u32; SIZE * SIZE];
    let factor = RESOLUTION / SIZE;
    let mut visible = false;

    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut alpha = 0.0;
            let mut sum = [0.0f32; 3];

            for sample_y in 0..factor {
                for sample_x in 0..factor {
                    let [red, green, blue, coverage] =
                        color[(y * factor + sample_y) * RESOLUTION + x * factor + sample_x];

                    alpha += coverage;
                    sum[0] += red * coverage;
                    sum[1] += green * coverage;
                    sum[2] += blue * coverage;
                }
            }

            if alpha <= 0.0 {
                continue;
            }

            let [red, green, blue] = sum.map(|channel| channel / alpha);
            let alpha = alpha / (factor * factor) as f32;

            visible = true;
            pixels[y * SIZE + x] = (to_byte(alpha) << 24)
                | (to_byte(red) << 16)
                | (to_byte(green) << 8)
                | to_byte(blue);
        }
    }

    visible.then(|| ItemIcon {
        width: SIZE as u32,
        height: SIZE as u32,
        frames: vec![pixels],
        sequence: Vec::new(),
    })
}

fn draw_triangle(
    triangle: [&Vertex; 3],
    tint: [f32; 3],
    texture: &Texture,
    color: &mut [[f32; 4]],
    depth: &mut [f32],
) {
    let scale = RESOLUTION as f32;
    let screen = triangle.map(|vertex| {
        [
            (0.5 + vertex.position[0]) * scale,
            (0.5 - vertex.position[1]) * scale,
        ]
    });
    let area = edge(screen[0], screen[1], screen[2]);

    if area.abs() <= f32::EPSILON {
        return;
    }

    let min_x = screen.iter().map(|point| point[0]).fold(f32::MAX, f32::min);
    let max_x = screen.iter().map(|point| point[0]).fold(f32::MIN, f32::max);
    let min_y = screen.iter().map(|point| point[1]).fold(f32::MAX, f32::min);
    let max_y = screen.iter().map(|point| point[1]).fold(f32::MIN, f32::max);
    let start_x = min_x.floor().max(0.0) as usize;
    let end_x = (max_x.ceil().min(scale) as usize).min(RESOLUTION);
    let start_y = min_y.floor().max(0.0) as usize;
    let end_y = (max_y.ceil().min(scale) as usize).min(RESOLUTION);

    for y in start_y..end_y {
        for x in start_x..end_x {
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let weights = [
                edge(screen[1], screen[2], point) / area,
                edge(screen[2], screen[0], point) / area,
                edge(screen[0], screen[1], point) / area,
            ];

            if weights.iter().any(|weight| *weight < 0.0) {
                continue;
            }

            let index = y * RESOLUTION + x;
            let z = interpolate(weights, triangle.map(|vertex| vertex.position[2]));

            if z <= depth[index] {
                continue;
            }

            let u = interpolate(weights, triangle.map(|vertex| vertex.uv[0]));
            let v = interpolate(weights, triangle.map(|vertex| vertex.uv[1]));
            let texel_x = ((u * texture.width as f32).floor() as isize)
                .clamp(0, texture.width as isize - 1) as usize;
            let texel_y = ((v * texture.height as f32).floor() as isize)
                .clamp(0, texture.height as isize - 1) as usize;

            let Some(&texel) = texture.pixels.get(texel_y * texture.stride + texel_x) else {
                continue;
            };
            let alpha = (texel >> 24) as f32 / 255.0;

            if alpha < 0.1 {
                continue;
            }

            depth[index] = z;
            color[index] = [
                ((texel >> 16) & 0xFF) as f32 / 255.0 * tint[0],
                ((texel >> 8) & 0xFF) as f32 / 255.0 * tint[1],
                (texel & 0xFF) as f32 / 255.0 * tint[2],
                alpha,
            ];
        }
    }
}

fn edge(a: [f32; 2], b: [f32; 2], point: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (point[1] - a[1]) - (b[1] - a[1]) * (point[0] - a[0])
}

fn interpolate(weights: [f32; 3], values: [f32; 3]) -> f32 {
    weights[0] * values[0] + weights[1] * values[1] + weights[2] * values[2]
}

fn to_byte(value: f32) -> u32 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u32
}
