use std::fmt::Write;

use neon_render::shader::{
    PushConstantBlock, ResourceAccess, ResourceKind, ScalarKind, ShaderResource, ShaderStage,
    VertexInput,
};

use crate::{CompiledEntryPoint, CompiledShader};

const SHADER: &str = "::neon_render::shader";
const COW: &str = "::std::borrow::Cow::Borrowed";

impl CompiledEntryPoint {
    fn emit(&self, out: &mut String, shader: &CompiledShader) {
        let ident = self.name.to_uppercase();
        let reflection = &self.reflection;

        emit_spirv(out, &ident, &self.spirv);
        emit_array(
            out,
            &format!("{ident}_VERTEX_INPUTS"),
            "VertexInput",
            reflection.vertex_inputs.iter().map(vertex_input).collect(),
        );
        emit_array(
            out,
            &format!("{ident}_RESOURCES"),
            "ShaderResource",
            reflection.resources.iter().map(resource).collect(),
        );
        emit_array(
            out,
            &format!("{ident}_PUSH_CONSTANTS"),
            "PushConstantBlock",
            reflection
                .push_constants
                .iter()
                .map(push_constant)
                .collect(),
        );

        line(
            out,
            format_args!(
                "pub static {ident}_REFLECTION: {SHADER}::Reflection<'static> = {SHADER}::Reflection {{"
            ),
        );
        line(
            out,
            format_args!("    vertex_inputs: {COW}(&{ident}_VERTEX_INPUTS),"),
        );
        line(
            out,
            format_args!("    resources: {COW}(&{ident}_RESOURCES),"),
        );
        line(
            out,
            format_args!("    push_constants: {COW}(&{ident}_PUSH_CONSTANTS),"),
        );
        line(out, format_args!("}};"));
        line(
            out,
            format_args!(
                "pub static {ident}: {SHADER}::ShaderModuleDescriptor<'static> = {SHADER}::ShaderModuleDescriptor {{"
            ),
        );
        line(
            out,
            format_args!(
                "    label: Some({:?}),",
                format!("{}::{}", shader.name, self.name)
            ),
        );
        line(out, format_args!("    stage: {},", stage(self.stage)));
        line(out, format_args!("    entry_point: {:?},", self.name));
        line(out, format_args!("    spirv: &{ident}_SPIRV,"));
        line(out, format_args!("    hlsl: HLSL,"));
        line(out, format_args!("    glsl: {:?},", self.glsl));
        line(out, format_args!("    reflection: &{ident}_REFLECTION,"));
        line(out, format_args!("}};"));
    }
}

pub fn emit_rust(shader: &CompiledShader) -> String {
    let mut out = String::new();

    line(
        &mut out,
        format_args!("pub static HLSL: &str = {:?};", shader.hlsl),
    );

    for entry_point in &shader.entry_points {
        out.push('\n');
        entry_point.emit(&mut out, shader);
    }

    out
}

fn line(out: &mut String, text: std::fmt::Arguments<'_>) {
    out.write_fmt(text).unwrap_or_default();
    out.push('\n');
}

fn emit_spirv(out: &mut String, ident: &str, words: &[u32]) {
    const WORDS_PER_LINE: usize = 8;

    line(
        out,
        format_args!("pub static {ident}_SPIRV: [u32; {}] = [", words.len()),
    );

    for chunk in words.chunks(WORDS_PER_LINE) {
        let formatted: Vec<String> = chunk.iter().map(|word| format!("0x{word:08x}")).collect();

        line(out, format_args!("    {},", formatted.join(", ")));
    }

    line(out, format_args!("];"));
}

fn emit_array(out: &mut String, ident: &str, ty: &str, items: Vec<String>) {
    line(
        out,
        format_args!(
            "static {ident}: [{SHADER}::{ty}<'static>; {}] = [",
            items.len()
        ),
    );

    for item in items {
        line(out, format_args!("    {item},"));
    }

    line(out, format_args!("];"));
}

fn vertex_input(input: &VertexInput<'_>) -> String {
    format!(
        "{SHADER}::VertexInput {{ name: {COW}({:?}), location: {}, scalar: {SHADER}::ScalarKind::{}, bit_width: {}, vector_size: {}, columns: {} }}",
        input.name.as_ref(),
        input.location,
        scalar(input.scalar),
        input.bit_width,
        input.vector_size,
        input.columns,
    )
}

fn resource(resource: &ShaderResource<'_>) -> String {
    format!(
        "{SHADER}::ShaderResource {{ name: {COW}({:?}), kind: {SHADER}::ResourceKind::{}, binding: {}, count: {}, access: {SHADER}::ResourceAccess::{} }}",
        resource.name.as_ref(),
        kind(resource.kind),
        resource.binding,
        resource.count,
        access(resource.access),
    )
}

fn push_constant(block: &PushConstantBlock<'_>) -> String {
    format!(
        "{SHADER}::PushConstantBlock {{ name: {COW}({:?}), offset: {}, size: {}, stage: {} }}",
        block.name.as_ref(),
        block.offset,
        block.size,
        stage(block.stage),
    )
}

fn stage(stage: ShaderStage) -> String {
    let names: Vec<String> = stage
        .iter_names()
        .map(|(name, _)| format!("{SHADER}::ShaderStage::{name}"))
        .collect();

    match names.split_first() {
        None => format!("{SHADER}::ShaderStage::empty()"),
        Some((first, rest)) => rest.iter().fold(first.clone(), |chain, name| {
            format!("{chain}.union({name})")
        }),
    }
}

fn scalar(kind: ScalarKind) -> &'static str {
    match kind {
        ScalarKind::Float => "Float",
        ScalarKind::Sint => "Sint",
        ScalarKind::Uint => "Uint",
        ScalarKind::Bool => "Bool",
    }
}

fn kind(kind: ResourceKind) -> &'static str {
    match kind {
        ResourceKind::UniformBuffer => "UniformBuffer",
        ResourceKind::StorageBuffer => "StorageBuffer",
        ResourceKind::SampledTexture => "SampledTexture",
        ResourceKind::StorageTexture => "StorageTexture",
        ResourceKind::Sampler => "Sampler",
    }
}

fn access(access: ResourceAccess) -> &'static str {
    match access {
        ResourceAccess::ReadOnly => "ReadOnly",
        ResourceAccess::WriteOnly => "WriteOnly",
        ResourceAccess::ReadWrite => "ReadWrite",
    }
}
