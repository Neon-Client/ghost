use std::sync::atomic::AtomicU32;

use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind, Register, code_asm::*};
use neon_mapping::{ADAPTER_CAPACITY, MAGIC, PENDING, THROW_FUNCTION_OFFSET, TlsConfig, VERSION};

use super::image::{Image, ImageError, Import, range, u32_at, u64_at};

pub struct TlsPlan {
    pub config: TlsConfig,
    pub initializer: u64,
    pub adapters: Vec<u8>,
    pub function_table: usize,
    pub function_count: u32,
    pub throw_exception: Option<u64>,
}

pub fn imports_code(
    image: &Image,
    imports: &[Import],
    base: u64,
    load: u64,
    get: u64,
    throw_exception: Option<u64>,
    handles: u64,
    free: u64,
) -> Result<Vec<u8>, ImageError> {
    let mut code = CodeAssembler::new(64)?;

    let mut failed = code.create_label();
    let mut done = code.create_label();

    // Save rbx and reserve the 32 byte shadow space the Windows x64 ABI requires
    code.push(rbx)?;
    code.sub(rsp, 32)?;

    for (index, import) in imports.iter().enumerate() {
        // rbx = LoadLibraryA(name), then store the handle so it can be freed later
        code.mov(rcx, base + import.name as u64)?;
        code.mov(rax, load)?;
        code.call(rax)?;
        code.test(rax, rax)?;
        code.jz(failed)?;
        code.mov(rbx, rax)?;
        code.mov(r10, handles + (index * 8) as u64)?;
        code.mov(qword_ptr(r10), rax)?;

        for &(symbol, iat) in &import.symbols {
            // The top bit marks an import by ordinal instead of by name
            let argument = if symbol & (1 << 63) != 0 {
                symbol & 0xffff
            } else {
                base + symbol
            };

            // rax = GetProcAddress(rbx, argument)
            code.mov(rcx, rbx)?;
            code.mov(rdx, argument)?;
            code.mov(rax, get)?;
            code.call(rax)?;
            code.test(rax, rax)?;
            code.jz(failed)?;

            if symbol & (1 << 63) == 0
                && image.string(symbol as usize)? == b"_CxxThrowException"
                && let Some(address) = throw_exception
            {
                // Keep the real _CxxThrowException and import our wrapper instead
                code.mov(
                    r10,
                    base + image.bytes.len() as u64 + THROW_FUNCTION_OFFSET as u64,
                )?;
                code.mov(qword_ptr(r10), rax)?;
                code.mov(rax, address)?;
            }
            // Write the resolved address into the import address table
            code.mov(r10, base + iat as u64)?;
            code.mov(qword_ptr(r10), rax)?;
        }
    }

    // Return 1 on success, or free every loaded library and return 0
    code.mov(eax, 1)?;
    code.jmp(done)?;
    code.set_label(&mut failed)?;
    release_imports(&mut code, handles, imports.len(), free)?;
    code.xor(eax, eax)?;
    code.set_label(&mut done)?;
    code.add(rsp, 32)?;
    code.pop(rbx)?;
    code.ret()?;

    Ok(code.assemble(0)?)
}

fn release_imports(
    code: &mut CodeAssembler,
    handles: u64,
    count: usize,
    free: u64,
) -> Result<(), ImageError> {
    for index in (0..count).rev() {
        let mut next = code.create_label();

        // FreeLibrary(handle) if it was loaded, then clear the slot
        code.mov(r10, handles + (index * 8) as u64)?;
        code.mov(rcx, qword_ptr(r10))?;
        code.test(rcx, rcx)?;
        code.jz(next)?;
        code.mov(rax, free)?;
        code.call(rax)?;
        code.mov(r10, handles + (index * 8) as u64)?;
        code.mov(qword_ptr(r10), 0)?;
        code.set_label(&mut next)?;
    }

    Ok(())
}

pub fn release_imports_code(handles: u64, count: usize, free: u64) -> Result<Vec<u8>, ImageError> {
    let mut code = CodeAssembler::new(64)?;

    // 32 bytes of shadow space plus 8 to align the stack to 16
    code.sub(rsp, 40)?;
    release_imports(&mut code, handles, count, free)?;
    code.mov(eax, 1)?;
    code.add(rsp, 40)?;
    code.ret()?;
    Ok(code.assemble(0)?)
}

pub fn entry_code(
    image: &Image,
    base: u64,
    add_table: u64,
    tls: &TlsPlan,
) -> Result<Vec<u8>, ImageError> {
    let mut code = CodeAssembler::new(64)?;

    let mut failed = code.create_label();
    let mut done = code.create_label();
    let count = image.exception_count()?;
    let adapters = base + image.bytes.len() as u64;

    // 32 bytes of shadow space plus 8 to align the stack to 16
    code.sub(rsp, 40)?;

    for (table, count, table_base) in [
        (base + image.headers.directories[3].rva as u64, count, base),
        (
            adapters + tls.function_table as u64,
            tls.function_count,
            adapters,
        ),
    ] {
        if count == 0 {
            continue;
        }

        // RtlAddFunctionTable(table, count, table_base)
        code.mov(rcx, table)?;
        code.mov(edx, count)?;
        code.mov(r8, table_base)?;
        code.mov(rax, add_table)?;
        code.call(rax)?;
        code.test(al, al)?;
        code.jz(failed)?;
    }

    // tls_initialize(config)
    code.mov(rcx, adapters + ADAPTER_CAPACITY as u64)?;
    code.mov(rax, tls.initializer)?;
    code.call(rax)?;
    code.test(eax, eax)?;
    code.jz(failed)?;
    // DllMain(base, DLL_PROCESS_ATTACH, null)
    code.mov(rcx, base)?;
    code.mov(edx, 1)?;
    code.xor(r8d, r8d)?;
    code.mov(rax, base + image.headers.entry as u64)?;
    code.call(rax)?;
    code.jmp(done)?;
    code.set_label(&mut failed)?;
    code.xor(eax, eax)?;
    code.set_label(&mut done)?;
    code.add(rsp, 40)?;
    code.ret()?;

    Ok(code.assemble(0)?)
}

fn xsave_size() -> Option<u32> {
    let features = std::arch::x86_64::__cpuid(1).ecx;

    // Bits 26 and 27 are XSAVE and OSXSAVE
    if features & (3 << 26) == 3 << 26 {
        return Some(std::arch::x86_64::__cpuid_count(0xd, 0).ebx); // XSAVE area size
    }

    None
}

fn adapter(getter: u64, destination: usize) -> Result<(Vec<u8>, Vec<u8>), ImageError> {
    let registers = [
        rax, rcx, rdx, rbx, rsp, rbp, rsi, rdi, r8, r9, r10, r11, r12, r13, r14, r15,
    ];
    let mut code = CodeAssembler::new(64)?;
    let mut unwind = Vec::new();

    // Unwind codes are pairs of prologue offset and operation, 2 is UWOP_ALLOC_SMALL of 8 bytes
    code.pushfq()?;
    unwind.extend([code.assemble(0)?.len() as u8, 2]);

    for (index, register) in registers.iter().enumerate() {
        if index == 4 {
            // rsp
            continue;
        }

        // UWOP_PUSH_NONVOL for registers the callee must preserve, UWOP_ALLOC_SMALL for the rest
        let operation = if matches!(index, 3 | 5 | 6 | 7 | 12..=15) {
            (index as u8) << 4
        } else {
            2
        };

        code.push(*register)?;
        unwind.extend([code.assemble(0)?.len() as u8, operation]);
    }

    code.mov(rbp, rsp)?;
    unwind.extend([code.assemble(0)?.len() as u8, 3]); // UWOP_SET_FPREG

    let prologue_size = code.assemble(0)?.len() as u8;
    let xsave = xsave_size();
    let state_size = xsave.unwrap_or(512);
    let mut stack_size = ((state_size + 63) & !63) + 64;

    // XSAVE needs a 64 byte aligned buffer
    code.and(rsp, -64)?;

    // Touch every page in order so the stack guard page can grow the stack
    while stack_size > 4096 {
        code.sub(rsp, 4096)?;
        code.mov(byte_ptr(rsp), 0)?;
        stack_size -= 4096;
    }

    code.sub(rsp, stack_size as i32)?;
    code.mov(byte_ptr(rsp), 0)?;

    if xsave.is_some() {
        // The XSAVE header must be zero before the first save
        for offset in (512..576).step_by(8) {
            code.mov(qword_ptr(rsp + 64 + offset), 0)?;
        }

        // Save every vector register state enabled in XCR0
        code.xor(ecx, ecx)?;
        code.xgetbv()?;
        code.xsave64(ptr(rsp + 64))?;
    } else {
        code.fxsave64(ptr(rsp + 64))?;
    }

    let register_index = if destination < 4 {
        destination
    } else {
        destination - 1
    };

    // Overwrite the saved destination register, so the pops below load the TLS array into it
    code.mov(rax, getter)?;
    code.call(rax)?;
    code.mov(qword_ptr(rbp + ((14 - register_index) * 8) as i32), rax)?;

    if xsave.is_some() {
        code.xor(ecx, ecx)?;
        code.xgetbv()?;
        code.xrstor64(ptr(rsp + 64))?;
    } else {
        code.fxrstor64(ptr(rsp + 64))?;
    }

    code.mov(rsp, rbp)?;

    for (index, register) in registers.iter().enumerate().rev() {
        if index != 4 {
            code.pop(*register)?;
        }
    }

    code.popfq()?;
    code.ret()?;

    // UNWIND_INFO: version 1, prologue size, code count, rbp (5) as the frame register
    let mut unwind_info = vec![1, prologue_size, (unwind.len() / 2) as u8, 5];

    for pair in unwind.as_chunks::<2>().0.iter().rev() {
        unwind_info.extend(pair);
    }

    while !unwind_info.len().is_multiple_of(4) {
        unwind_info.push(0);
    }

    Ok((code.assemble(0)?, unwind_info))
}

fn tls_destination(instruction: &Instruction) -> Result<Option<usize>, ImageError> {
    // Match only reads of gs:[0x58], the TEB field holding the TLS array
    if instruction.memory_segment() != Register::GS
        || !instruction.op_kinds().any(|kind| kind == OpKind::Memory)
        || instruction.memory_displacement64() != 0x58
        || instruction.memory_base() != Register::None
        || instruction.memory_index() != Register::None
        || instruction.mnemonic() == Mnemonic::Lea
    {
        return Ok(None);
    }

    let destination = instruction.op0_register();

    if instruction.mnemonic() != Mnemonic::Mov
        || instruction.op0_kind() != OpKind::Register
        || instruction.op1_kind() != OpKind::Memory
        || instruction.len() < 5 // too short to hold a call
        || !(Register::RAX..=Register::R15).contains(&destination)
        || destination == Register::RSP
    {
        return Err(ImageError::TlsInstruction {
            rva: instruction.ip() as usize,
        });
    }

    Ok(Some(destination as usize - Register::RAX as usize))
}

pub fn prepare_tls(image: &mut Image, base: u64) -> Result<TlsPlan, ImageError> {
    let directory = image.headers.directories[9]; // IMAGE_DIRECTORY_ENTRY_TLS
    let (initializer, getter) = image.runtime_exports(base)?;
    let mut plan = TlsPlan {
        config: TlsConfig {
            magic: MAGIC,
            version: VERSION,
            status: AtomicU32::new(PENDING),
            image_base: base,
            template_address: base,
            template_size: 0,
            zero_fill: 0,
            alignment: 16,
            callbacks: 0,
            entry_point: base + image.headers.entry as u64,
            image_size: image.bytes.len() as u64,
            function_table: if image.exception_count()? == 0 {
                0
            } else {
                base + image.headers.directories[3].rva as u64
            },
            adapter_table: 0,
            import_handles: base
                + image.bytes.len() as u64
                + neon_mapping::IMPORT_HANDLES_OFFSET as u64,
            import_count: 0,
            fls_alloc: 0,
            fls_free: 0,
            fls_get_value: 0,
            fls_set_value: 0,
            get_process_heap: 0,
            heap_alloc: 0,
            heap_free: 0,
            get_last_error: 0,
            set_last_error: 0,
        },
        initializer,
        adapters: Vec::new(),
        function_table: 0,
        function_count: 0,
        throw_exception: None,
    };

    if directory.size == 0 {
        return Ok(plan);
    }

    if directory.size < 40 {
        return Err(ImageError::TlsDirectory {
            size: directory.size,
        });
    }

    let start = u64_at(&image.bytes, directory.rva)?;
    let end = u64_at(&image.bytes, directory.rva + 8)?;
    let index = u64_at(&image.bytes, directory.rva + 16)?;
    let callbacks = u64_at(&image.bytes, directory.rva + 24)?;
    let zero_fill = u32_at(&image.bytes, directory.rva + 32)?;
    let characteristics = u32_at(&image.bytes, directory.rva + 36)?;
    let validate = |address: u64, length: usize| -> Result<usize, ImageError> {
        let offset = address
            .checked_sub(base)
            .filter(|&offset| offset <= image.bytes.len() as u64)
            .ok_or(ImageError::TlsAddress { address, length })? as usize;

        range(image.bytes.len(), offset, length)
            .map_err(|_| ImageError::TlsAddress { address, length })?;
        Ok(offset)
    };

    if end < start || end - start > 16 * 1024 * 1024 || zero_fill > 16 * 1024 * 1024 {
        return Err(ImageError::TlsSize {
            start,
            end,
            zero_fill,
        });
    }

    validate(start, (end - start) as usize)?;

    let index_offset = validate(index, 4)?;

    if callbacks != 0 {
        let mut address = callbacks;

        loop {
            let offset = validate(address, 8)?;
            let function = u64_at(&image.bytes, offset)?;

            if function == 0 {
                break;
            }

            validate(function, 1)?;
            address += 8;
        }
    }

    // Bits 20 to 23 hold the alignment as log2 + 1
    let alignment_code = (characteristics >> 20) & 0xf;
    let alignment = if alignment_code == 0 {
        16
    } else {
        1u64 << (alignment_code - 1)
    };
    let mut accesses = Vec::new();

    plan.config.template_address = start;
    plan.config.template_size = end - start;
    plan.config.zero_fill = zero_fill as u64;
    plan.config.alignment = alignment.max(16);
    plan.config.callbacks = callbacks;

    for section in &image.headers.sections {
        if section.characteristics & 0x20000000 == 0 {
            // IMAGE_SCN_MEM_EXECUTE
            continue;
        }

        let mut decoder = Decoder::with_ip(
            64,
            &image.bytes[section.rva..section.rva + section.size],
            section.rva as u64,
            DecoderOptions::NONE,
        );

        while decoder.can_decode() {
            let instruction = decoder.decode();

            if instruction.is_invalid() {
                decoder.set_position(instruction.ip() as usize - section.rva + 1)?;
                decoder.set_ip(instruction.ip() + 1);
                continue;
            }

            let Some(destination) = tls_destination(&instruction)? else {
                continue;
            };

            accesses.push((instruction.ip() as usize, instruction.len(), destination));
        }
    }

    let mut adapters = [None; 16];
    let mut functions = Vec::new();

    for &(_, _, destination) in &accesses {
        if adapters[destination].is_some() {
            continue;
        }

        let (code, unwind) = adapter(getter, destination)?;

        while !plan.adapters.len().is_multiple_of(16) {
            plan.adapters.push(0x90); // nop
        }

        let start = plan.adapters.len() as u32;

        adapters[destination] = Some(start);
        plan.adapters.extend(code);

        let end = plan.adapters.len() as u32;

        while !plan.adapters.len().is_multiple_of(4) {
            plan.adapters.push(0);
        }

        let unwind_offset = plan.adapters.len() as u32;

        plan.adapters.extend(unwind);
        functions.extend(start.to_le_bytes());
        functions.extend(end.to_le_bytes());
        functions.extend(unwind_offset.to_le_bytes());
    }

    plan.function_table = plan.adapters.len();
    plan.function_count = (functions.len() / 12) as u32;
    plan.adapters.extend(functions);

    if plan.adapters.len() > ADAPTER_CAPACITY {
        return Err(ImageError::TlsAdapterSize {
            size: plan.adapters.len(),
        });
    }

    for (rva, length, destination) in accesses {
        let target = image.bytes.len() + adapters[destination].unwrap() as usize;
        let displacement = target as i64 - (rva + 5) as i64;
        let relative = i32::try_from(displacement)
            .map_err(|_| ImageError::TlsAdapterRange { displacement })?;

        // Replace the TLS read with a relative call to the adapter and fill the rest with nops
        image.bytes[rva] = 0xe8; // call rel32
        image.bytes[rva + 1..rva + 5].copy_from_slice(&relative.to_le_bytes());
        image.bytes[rva + 5..rva + length].fill(0x90); // nop
    }

    image.bytes[index_offset..index_offset + 4].fill(0);
    Ok(plan)
}

pub fn prepare_exceptions(
    image: &Image,
    imports: &[Import],
    base: u64,
    raise_exception: u64,
    plan: &mut TlsPlan,
) -> Result<(), ImageError> {
    let mut needs_throw = false;

    for import in imports {
        for &(symbol, _) in &import.symbols {
            if symbol & (1 << 63) == 0 && image.string(symbol as usize)? == b"_CxxThrowException" {
                needs_throw = true;
            }
        }
    }

    if !needs_throw {
        return Ok(());
    }

    let mut code = CodeAssembler::new(64)?;

    let mut original = code.create_label();

    // Forward to the real function unless the ThrowInfo in rdx lies inside our image
    code.sub(rsp, 72)?;
    code.mov(rax, base)?;
    code.cmp(rdx, rax)?;
    code.jb(original)?;
    code.mov(rax, base + image.bytes.len() as u64)?;
    code.cmp(rdx, rax)?;
    code.jae(original)?;
    // Also forward pure (0x08) and WinRT (0x10) exceptions
    code.test(byte_ptr(rdx), 0x18)?;
    code.jnz(original)?;
    // Exception parameters: MSVC C++ magic, object, ThrowInfo, image base
    code.mov(qword_ptr(rsp + 32), 0x19930520)?;
    code.mov(qword_ptr(rsp + 40), rcx)?;
    code.mov(qword_ptr(rsp + 48), rdx)?;
    code.mov(rax, base)?;
    code.mov(qword_ptr(rsp + 56), rax)?;
    // RaiseException(MSVC C++ exception, EXCEPTION_NONCONTINUABLE, 4, parameters)
    code.mov(ecx, 0xe06d7363u32)?;
    code.mov(edx, 1)?;
    code.mov(r8d, 4)?;
    code.lea(r9, ptr(rsp + 32))?;
    code.mov(rax, raise_exception)?;
    code.call(rax)?;
    code.ud2()?; // never returns
    code.set_label(&mut original)?;
    code.mov(
        rax,
        base + image.bytes.len() as u64 + THROW_FUNCTION_OFFSET as u64,
    )?;
    // Drop our stack frame and jump to the original function
    code.add(rsp, 72)?;
    code.jmp(qword_ptr(rax))?;

    let mut functions = plan.adapters.split_off(plan.function_table);

    while !plan.adapters.len().is_multiple_of(16) {
        plan.adapters.push(0x90); // nop
    }

    let start = plan.adapters.len() as u32;

    plan.adapters.extend(code.assemble(0)?);

    let end = plan.adapters.len() as u32;

    while !plan.adapters.len().is_multiple_of(4) {
        plan.adapters.push(0);
    }

    let unwind = plan.adapters.len() as u32;

    // UNWIND_INFO: version 1, 4 byte prologue, one code, UWOP_ALLOC_SMALL of 72 bytes
    plan.adapters.extend([1, 4, 1, 0, 4, 0x82, 0, 0]);
    plan.function_table = plan.adapters.len();
    plan.function_count += 1;
    functions.extend(start.to_le_bytes());
    functions.extend(end.to_le_bytes());
    functions.extend(unwind.to_le_bytes());
    plan.adapters.extend(functions);

    if plan.adapters.len() > ADAPTER_CAPACITY {
        return Err(ImageError::TlsAdapterSize {
            size: plan.adapters.len(),
        });
    }

    plan.throw_exception = Some(base + image.bytes.len() as u64 + start as u64);
    Ok(())
}
