use std::borrow::Cow;

use naga::{
    AddressSpace, Binding, EntryPoint, GlobalVariable, ImageClass, Module, StorageAccess, Type,
    TypeInner, proc::Layouter, valid::ModuleInfo,
};
use neon_render::shader::{
    HLSL_CBUFFER_REGISTERS, HLSL_SAMPLER_REGISTERS, HLSL_SRV_REGISTERS, HLSL_UAV_REGISTERS,
    PushConstantBlock, Reflection, ResourceAccess, ResourceKind, ScalarKind, ShaderResource,
    ShaderStage, VertexInput,
};

use crate::error::ShaderError;

pub(crate) fn stage(stage: naga::ShaderStage) -> ShaderStage {
    match stage {
        naga::ShaderStage::Vertex => ShaderStage::VERTEX,
        naga::ShaderStage::Fragment => ShaderStage::FRAGMENT,
        naga::ShaderStage::Compute => ShaderStage::COMPUTE,
        other => unreachable!(
            "neon shaders use only vertex, fragment, and compute stages, found {other:?}"
        ),
    }
}

pub(crate) fn global_name(variable: &GlobalVariable) -> String {
    match (&variable.name, &variable.binding) {
        (Some(name), _) => name.clone(),
        (None, Some(binding)) => format!("binding{}", binding.binding),
        (None, None) => String::from("push_constants"),
    }
}

pub(crate) fn check_bindings(name: &str, module: &Module) -> Result<(), ShaderError> {
    for (_, variable) in module.global_variables.iter() {
        let Some(binding) = &variable.binding else {
            continue;
        };
        let resource = global_name(variable);

        if binding.group != 0 {
            return Err(ShaderError::UnsupportedBindGroup {
                name: name.to_owned(),
                resource,
                group: binding.group,
            });
        }

        if matches!(
            module.types[variable.ty].inner,
            TypeInner::BindingArray { .. }
        ) {
            return Err(ShaderError::BindingArray {
                name: name.to_owned(),
                resource,
            });
        }

        let (register, limit) = register_class(module, variable);

        if binding.binding >= limit {
            return Err(ShaderError::RegisterOutOfRange {
                name: name.to_owned(),
                resource,
                register,
                binding: binding.binding,
                limit,
            });
        }
    }

    Ok(())
}

fn register_class(module: &Module, variable: &GlobalVariable) -> (char, u32) {
    let srv = ('t', HLSL_SRV_REGISTERS);
    let uav = ('u', HLSL_UAV_REGISTERS);

    match variable.space {
        AddressSpace::Uniform => ('b', HLSL_CBUFFER_REGISTERS),
        AddressSpace::Storage { access } if access.contains(StorageAccess::STORE) => uav,
        AddressSpace::Storage { .. } => srv,
        _ => match module.types[variable.ty].inner {
            TypeInner::Sampler { .. } => ('s', HLSL_SAMPLER_REGISTERS),
            TypeInner::Image {
                class: ImageClass::Storage { .. },
                ..
            } => uav,
            _ => srv,
        },
    }
}

pub(crate) fn reflect(
    name: &str,
    module: &Module,
    info: &ModuleInfo,
    layouter: &Layouter,
    index: usize,
) -> Result<Reflection<'static>, ShaderError> {
    let entry_point = &module.entry_points[index];
    let entry_stage = stage(entry_point.stage);
    let uses = info.get_entry_point(index);

    let vertex_inputs = match entry_point.stage {
        naga::ShaderStage::Vertex => vertex_inputs(name, module, entry_point)?,
        _ => Vec::new(),
    };

    let mut resources = Vec::new();
    let mut push_constants = Vec::new();

    for (handle, variable) in module.global_variables.iter() {
        if uses[handle].is_empty() {
            continue;
        }

        let resource_name = Cow::Owned(global_name(variable));

        if variable.space == AddressSpace::Immediate {
            push_constants.push(PushConstantBlock {
                name: resource_name,
                offset: 0,
                size: layouter[variable.ty].size,
                stage: entry_stage,
            });
            continue;
        }

        let Some(binding) = &variable.binding else {
            continue;
        };

        let Some((kind, access)) = resource_kind(variable, &module.types[variable.ty]) else {
            continue;
        };

        resources.push(ShaderResource {
            name: resource_name,
            kind,
            binding: binding.binding,
            count: 1,
            access,
        });
    }

    resources.sort_by_key(|resource| resource.binding);

    Ok(Reflection {
        vertex_inputs: Cow::Owned(vertex_inputs),
        resources: Cow::Owned(resources),
        push_constants: Cow::Owned(push_constants),
    })
}

fn resource_kind(variable: &GlobalVariable, ty: &Type) -> Option<(ResourceKind, ResourceAccess)> {
    match (variable.space, &ty.inner) {
        (AddressSpace::Uniform, _) => Some((ResourceKind::UniformBuffer, ResourceAccess::ReadOnly)),

        (AddressSpace::Storage { access }, _) => {
            Some((ResourceKind::StorageBuffer, storage_access(access)))
        }

        (AddressSpace::Handle, TypeInner::Sampler { .. }) => {
            Some((ResourceKind::Sampler, ResourceAccess::ReadOnly))
        }

        (
            AddressSpace::Handle,
            TypeInner::Image {
                class: ImageClass::Storage { access, .. },
                ..
            },
        ) => Some((ResourceKind::StorageTexture, storage_access(*access))),

        (AddressSpace::Handle, TypeInner::Image { .. }) => {
            Some((ResourceKind::SampledTexture, ResourceAccess::ReadOnly))
        }

        _ => None,
    }
}

fn storage_access(access: StorageAccess) -> ResourceAccess {
    let reads = access.contains(StorageAccess::LOAD);
    let writes = access.contains(StorageAccess::STORE);

    match (reads, writes) {
        (true, true) => ResourceAccess::ReadWrite,
        (false, true) => ResourceAccess::WriteOnly,
        _ => ResourceAccess::ReadOnly,
    }
}

fn vertex_inputs(
    name: &str,
    module: &Module,
    entry_point: &EntryPoint,
) -> Result<Vec<VertexInput<'static>>, ShaderError> {
    let mut inputs = Vec::new();

    for argument in &entry_point.function.arguments {
        match (&argument.binding, &module.types[argument.ty].inner) {
            (Some(binding), inner) => {
                if let Some(input) =
                    vertex_input(name, entry_point, binding, argument.name.as_deref(), inner)?
                {
                    inputs.push(input);
                }
            }

            (None, TypeInner::Struct { members, .. }) => {
                for member in members {
                    let Some(binding) = &member.binding else {
                        continue;
                    };
                    let inner = &module.types[member.ty].inner;

                    if let Some(input) =
                        vertex_input(name, entry_point, binding, member.name.as_deref(), inner)?
                    {
                        inputs.push(input);
                    }
                }
            }

            (None, _) => {}
        }
    }

    inputs.sort_by_key(|input| input.location);

    Ok(inputs)
}

fn vertex_input(
    name: &str,
    entry_point: &EntryPoint,
    binding: &Binding,
    input_name: Option<&str>,
    inner: &TypeInner,
) -> Result<Option<VertexInput<'static>>, ShaderError> {
    let Binding::Location { location, .. } = *binding else {
        return Ok(None);
    };

    let Some((scalar, width, vector_size, columns)) = shape(inner) else {
        return Err(ShaderError::VertexInputType {
            name: name.to_owned(),
            entry_point: entry_point.name.clone(),
            location,
        });
    };

    let Some(scalar) = scalar_kind(scalar.kind) else {
        return Err(ShaderError::VertexInputType {
            name: name.to_owned(),
            entry_point: entry_point.name.clone(),
            location,
        });
    };

    Ok(Some(VertexInput {
        name: Cow::Owned(input_name.map_or_else(|| format!("location{location}"), str::to_owned)),
        location,
        scalar,
        bit_width: u32::from(width) * 8,
        vector_size,
        columns,
    }))
}

fn shape(inner: &TypeInner) -> Option<(naga::Scalar, u8, u32, u32)> {
    match *inner {
        TypeInner::Scalar(scalar) => Some((scalar, scalar.width, 1, 1)),
        TypeInner::Vector { size, scalar } => Some((scalar, scalar.width, size as u32, 1)),
        TypeInner::Matrix {
            columns,
            rows,
            scalar,
        } => Some((scalar, scalar.width, rows as u32, columns as u32)),
        _ => None,
    }
}

fn scalar_kind(kind: naga::ScalarKind) -> Option<ScalarKind> {
    match kind {
        naga::ScalarKind::Float => Some(ScalarKind::Float),
        naga::ScalarKind::Sint => Some(ScalarKind::Sint),
        naga::ScalarKind::Uint => Some(ScalarKind::Uint),
        naga::ScalarKind::Bool => Some(ScalarKind::Bool),
        naga::ScalarKind::AbstractInt | naga::ScalarKind::AbstractFloat => None,
    }
}
