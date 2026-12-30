mod emit;
mod error;
mod reflect;

pub use emit::emit_rust;
pub use error::ShaderError;
use naga::{
    AddressSpace, GlobalVariable, Handle, Module, ResourceBinding,
    back::{glsl, hlsl, spv},
    proc::{BoundsCheckPolicies, Layouter},
    valid::{Capabilities, ModuleInfo, ValidationFlags, Validator},
};
use neon_render::shader::{HLSL_PUSH_CONSTANT_REGISTER, Reflection, ShaderStage};

pub const GLSL_PUSH_CONSTANTS: &str = "neon_push_constants";
pub const SPIRV_VERSION: (u8, u8) = (1, 5);
pub const HLSL_SHADER_MODEL: hlsl::ShaderModel = hlsl::ShaderModel::V5_0;

const PUSH_CONSTANT_KEY: ResourceBinding = ResourceBinding {
    group: 1,
    binding: 0,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledEntryPoint {
    pub name: String,
    pub stage: ShaderStage,
    pub spirv: Vec<u32>,
    pub glsl: String,
    pub reflection: Reflection<'static>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompiledShader {
    pub name: String,
    pub hlsl: String,
    pub entry_points: Vec<CompiledEntryPoint>,
}

pub fn compile(name: &str, wgsl: &str) -> Result<CompiledShader, ShaderError> {
    let module = naga::front::wgsl::parse_str(wgsl).map_err(|source| ShaderError::Parse {
        name: name.to_owned(),
        message: source.emit_to_string(wgsl),
        source: Box::new(source),
    })?;

    reflect::check_bindings(name, &module)?;

    let info = validator()
        .validate(&module)
        .map_err(|source| ShaderError::Validation {
            name: name.to_owned(),
            message: source.emit_to_string(wgsl),
            source: Box::new(source),
        })?;

    let mut layouter = Layouter::default();

    layouter
        .update(module.to_ctx())
        .map_err(|source| ShaderError::Layout {
            name: name.to_owned(),
            source,
        })?;

    let hlsl = write_hlsl(name, wgsl, &module)?;
    let entry_points = module
        .entry_points
        .iter()
        .enumerate()
        .map(|(index, entry_point)| {
            Ok(CompiledEntryPoint {
                name: entry_point.name.clone(),
                stage: reflect::stage(entry_point.stage),
                spirv: write_spirv(name, &module, &info, entry_point)?,
                glsl: match entry_point.stage {
                    naga::ShaderStage::Vertex | naga::ShaderStage::Fragment => {
                        write_glsl(name, wgsl, &module, entry_point)?
                    }

                    _ => String::new(),
                },
                reflection: reflect::reflect(name, &module, &info, &layouter, index)?,
            })
        })
        .collect::<Result<Vec<_>, ShaderError>>()?;

    Ok(CompiledShader {
        name: name.to_owned(),
        hlsl,
        entry_points,
    })
}

fn validator() -> Validator {
    Validator::new(ValidationFlags::all(), Capabilities::IMMEDIATES)
}

fn write_spirv(
    name: &str,
    module: &Module,
    info: &ModuleInfo,
    entry_point: &naga::EntryPoint,
) -> Result<Vec<u32>, ShaderError> {
    let options = spv::Options {
        lang_version: SPIRV_VERSION,
        flags: spv::WriterFlags::ADJUST_COORDINATE_SPACE
            | spv::WriterFlags::LABEL_VARYINGS
            | spv::WriterFlags::CLAMP_FRAG_DEPTH,
        ..spv::Options::default()
    };

    let pipeline = spv::PipelineOptions {
        shader_stage: entry_point.stage,
        entry_point: entry_point.name.clone(),
    };

    spv::write_vec(module, info, &options, Some(&pipeline)).map_err(|source| ShaderError::SpvOut {
        name: name.to_owned(),
        entry_point: entry_point.name.clone(),
        source,
    })
}

fn write_glsl(
    name: &str,
    wgsl: &str,
    module: &Module,
    entry_point: &naga::EntryPoint,
) -> Result<String, ShaderError> {
    let (module, block) = push_constants_as_cbuffer(module);

    let info = validator()
        .validate(&module)
        .map_err(|source| ShaderError::PushConstantLayout {
            name: name.to_owned(),
            block: block.unwrap_or_default(),
            message: source.emit_to_string(wgsl),
            source: Box::new(source),
        })?;

    let options = glsl::Options {
        version: glsl::Version::Desktop(330),
        writer_flags: glsl::WriterFlags::empty(),
        ..glsl::Options::default()
    };
    let pipeline = glsl::PipelineOptions {
        shader_stage: entry_point.stage,
        entry_point: entry_point.name.clone(),
        multiview: None,
    };
    let error = |source| ShaderError::GlslOut {
        name: name.to_owned(),
        entry_point: entry_point.name.clone(),
        source,
    };

    let mut source = String::new();

    let reflection = glsl::Writer::new(
        &mut source,
        &module,
        &info,
        &options,
        &pipeline,
        BoundsCheckPolicies::default(),
    )
    .map_err(error)?
    .write()
    .map_err(error)?;

    let binding = |handle: Handle<GlobalVariable>| {
        module.global_variables[handle]
            .binding
            .as_ref()
            .map_or(0, |binding| binding.binding)
    };

    for (handle, emitted) in &reflection.uniforms {
        let renamed = if module.global_variables[*handle].binding == Some(PUSH_CONSTANT_KEY) {
            GLSL_PUSH_CONSTANTS.to_owned()
        } else {
            format!("neon_uniform_{}", binding(*handle))
        };

        source = source.replace(
            &format!("uniform {emitted} "),
            &format!("uniform {renamed} "),
        );

        if let Some(binding) = &module.global_variables[*handle].binding {
            let member = format!("_group_{}_binding_{}_", binding.group, binding.binding);

            for stage in ["vs", "fs"] {
                source = source.replace(&format!("{member}{stage}"), &format!("{renamed}_value"));
            }
        }
    }

    for (emitted, mapping) in &reflection.texture_mapping {
        let renamed = format!(
            "neon_texture_{}_{}",
            binding(mapping.texture),
            mapping.sampler.map_or(0, binding)
        );

        source = source.replace(emitted.as_str(), &renamed);
    }

    Ok(source)
}

fn push_constants_as_cbuffer(module: &Module) -> (Module, Option<String>) {
    let mut rewritten = module.clone();
    let mut block = None;

    for (_, variable) in rewritten.global_variables.iter_mut() {
        if variable.space == AddressSpace::Immediate {
            block = Some(reflect::global_name(variable));
            variable.space = AddressSpace::Uniform;
            variable.binding = Some(PUSH_CONSTANT_KEY);
        }
    }

    (rewritten, block)
}

fn write_hlsl(name: &str, wgsl: &str, module: &Module) -> Result<String, ShaderError> {
    let (module, block) = push_constants_as_cbuffer(module);

    let info = validator()
        .validate(&module)
        .map_err(|source| ShaderError::PushConstantLayout {
            name: name.to_owned(),
            block: block.unwrap_or_default(),
            message: source.emit_to_string(wgsl),
            source: Box::new(source),
        })?;

    let mut binding_map = hlsl::BindingMap::default();

    for (_, variable) in module.global_variables.iter() {
        let Some(binding) = &variable.binding else {
            continue;
        };

        let register = if *binding == PUSH_CONSTANT_KEY {
            HLSL_PUSH_CONSTANT_REGISTER
        } else {
            binding.binding
        };

        binding_map.insert(
            *binding,
            hlsl::BindTarget {
                space: 0,
                register,
                binding_array_size: None,
                dynamic_storage_buffer_offsets_index: None,
                restrict_indexing: true,
            },
        );
    }

    let options = hlsl::Options {
        shader_model: HLSL_SHADER_MODEL,
        binding_map,
        fake_missing_bindings: true,
        special_constants_binding: None,
        immediates_target: None,
        zero_initialize_workgroup_memory: true,
        restrict_indexing: true,
        ..hlsl::Options::default()
    };

    let pipeline_options = hlsl::PipelineOptions::default();

    let mut source = String::new();
    let reflection = hlsl::Writer::new(&mut source, &options, &pipeline_options)
        .write(&module, &info, None)
        .map_err(|source| ShaderError::HlslOut {
            name: name.to_owned(),
            source,
        })?;

    for (entry_point, emitted) in module.entry_points.iter().zip(reflection.entry_point_names) {
        let emitted = emitted.map_err(|source| ShaderError::HlslEntryPoint {
            name: name.to_owned(),
            entry_point: entry_point.name.clone(),
            source,
        })?;

        if emitted != entry_point.name {
            return Err(ShaderError::EntryPointRenamed {
                name: name.to_owned(),
                entry_point: entry_point.name.clone(),
                hlsl: emitted,
            });
        }
    }

    let mut rewritten = String::with_capacity(source.len());

    for line in source.lines() {
        let heap_declaration = line.starts_with("SamplerState nagaSamplerHeap[")
            || line.starts_with("SamplerComparisonState nagaComparisonSamplerHeap[")
            || (line.starts_with("StructuredBuffer<uint> nagaGroup")
                && line.contains("SamplerIndexArray"));

        if heap_declaration {
            continue;
        }

        if !line.contains("SamplerHeap[") {
            rewritten.push_str(line);
            rewritten.push('\n');
            continue;
        }

        let sampler = line
            .strip_prefix("static const ")
            .and_then(|rest| rest.split_once(" = "))
            .and_then(|(declaration, access)| {
                let register = access
                    .strip_suffix("]];")?
                    .rsplit_once('[')?
                    .1
                    .parse::<u32>()
                    .ok()?;
                Some((declaration, register))
            });

        let Some((declaration, register)) = sampler else {
            return Err(ShaderError::SamplerHeap {
                name: name.to_owned(),
                line: line.to_owned(),
            });
        };

        rewritten.push_str(&format!("{declaration} : register(s{register});\n"));
    }

    Ok(rewritten)
}

pub fn build(files: &[&str]) {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR is set by cargo");
    let out =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR is set by cargo"));
    let root = std::path::Path::new(&manifest);

    let mut index = String::new();

    for file in files {
        let path = root.join(file);
        let stem = std::path::Path::new(file)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_else(|| panic!("{file}: shader name is not valid UTF-8"));

        println!("cargo::rerun-if-changed={}", path.display());

        let source = std::fs::read_to_string(&path)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let compiled =
            compile(stem, &source).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let target = out.join(format!("{stem}.rs"));

        std::fs::write(&target, emit_rust(&compiled))
            .unwrap_or_else(|error| panic!("{}: {error}", target.display()));

        let module = stem.replace('-', "_");

        index.push_str(&format!(
            "pub mod {module} {{ include!(concat!(env!(\"OUT_DIR\"), \"/{stem}.rs\")); }}\n"
        ));
    }

    let target = out.join("shaders.rs");

    std::fs::write(&target, index).unwrap_or_else(|error| panic!("{}: {error}", target.display()));
}
