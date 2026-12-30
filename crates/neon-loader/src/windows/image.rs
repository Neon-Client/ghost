use std::ops::Range;

use neon_mapping::EXPORTS_MAGIC;

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("image range {offset:#x}+{length:#x} exceeds {size:#x} bytes")]
    Range {
        offset: usize,
        length: usize,
        size: usize,
    },

    #[error("invalid DOS signature {signature:#x}")]
    DosSignature { signature: u16 },

    #[error("invalid PE signature {signature:#x}")]
    PeSignature { signature: u32 },

    #[error("unsupported PE machine {machine:#x}; AMD64 is required")]
    Machine { machine: u16 },

    #[error("invalid PE optional header: size {size}, magic {magic:#x}, directories {directories}")]
    OptionalHeader {
        size: u16,
        magic: u16,
        directories: u32,
    },

    #[error("PE characteristics {characteristics:#x} do not describe a DLL")]
    NotDll { characteristics: u16 },

    #[error("invalid image size {image}, headers size {headers}, section table end {sections_end}")]
    Layout {
        image: usize,
        headers: usize,
        sections_end: usize,
    },

    #[error("invalid entry point RVA {rva:#x}")]
    EntryPoint { rva: usize },

    #[error("invalid PE directory {index}: RVA {rva:#x}, size {size:#x}")]
    Directory {
        index: usize,
        rva: usize,
        size: usize,
    },

    #[error("unterminated image string at {offset:#x}")]
    String { offset: usize },

    #[error("unterminated import descriptor table")]
    ImportTable,

    #[error("import descriptor at {offset:#x} has no address table")]
    ImportAddressTable { offset: usize },

    #[error("image cannot be relocated from {preferred:#x} to {base:#x}")]
    MissingRelocations { preferred: u64, base: u64 },

    #[error("invalid relocation block at {offset:#x} with size {size}")]
    RelocationBlock { offset: usize, size: usize },

    #[error("unsupported relocation type {kind} at {offset:#x}")]
    RelocationType { kind: u16, offset: usize },

    #[error("runtime exports are missing; rebuild the library with the current mapping protocol")]
    MissingExports,

    #[error("runtime export address {address:#x} has no file-backed code")]
    ExportAddress { address: u64 },

    #[error("exception directory size {size} is not a multiple of 12")]
    ExceptionTable { size: usize },

    #[error("invalid unwind function at {offset:#x}: {begin:#x}..{end:#x}, unwind {unwind:#x}")]
    UnwindFunction {
        offset: usize,
        begin: usize,
        end: usize,
        unwind: usize,
    },

    #[error("delay imports are unsupported")]
    DelayImports,

    #[error("invalid TLS directory size {size}")]
    TlsDirectory { size: usize },

    #[error("invalid TLS address {address:#x} with length {length}")]
    TlsAddress { address: u64, length: usize },

    #[error("invalid TLS template range {start:#x}..{end:#x} or zero fill {zero_fill}")]
    TlsSize {
        start: u64,
        end: u64,
        zero_fill: u32,
    },

    #[error("unsupported TLS instruction at {rva:#x}")]
    TlsInstruction { rva: usize },

    #[error("TLS adapter size {size} exceeds its reserved capacity")]
    TlsAdapterSize { size: usize },

    #[error("TLS adapter displacement {displacement} is out of range")]
    TlsAdapterRange { displacement: i64 },

    #[error("could not assemble mapping code")]
    Assemble(#[from] iced_x86::IcedError),
}

pub fn range(size: usize, offset: usize, length: usize) -> Result<Range<usize>, ImageError> {
    if offset > size || length > size - offset {
        return Err(ImageError::Range {
            offset,
            length,
            size,
        });
    }

    Ok(offset..offset + length)
}

pub fn u16_at(data: &[u8], offset: usize) -> Result<u16, ImageError> {
    Ok(u16::from_le_bytes(
        data[range(data.len(), offset, 2)?].try_into().unwrap(),
    ))
}

pub fn u32_at(data: &[u8], offset: usize) -> Result<u32, ImageError> {
    Ok(u32::from_le_bytes(
        data[range(data.len(), offset, 4)?].try_into().unwrap(),
    ))
}

pub fn u64_at(data: &[u8], offset: usize) -> Result<u64, ImageError> {
    Ok(u64::from_le_bytes(
        data[range(data.len(), offset, 8)?].try_into().unwrap(),
    ))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Directory {
    pub rva: usize,
    pub size: usize,
}

#[derive(Debug)]
pub struct Section {
    pub rva: usize,
    pub size: usize,
    pub raw_offset: usize,
    pub raw_size: usize,
    pub characteristics: u32,
}

#[derive(Debug)]
pub struct Headers {
    pub size: usize,
    pub headers_size: usize,
    pub preferred: u64,
    pub entry: usize,
    pub characteristics: u16,
    pub directories: [Directory; 16],
    pub sections: Vec<Section>,
}

impl Headers {
    pub fn parse(raw: &[u8]) -> Result<Self, ImageError> {
        let signature = u16_at(raw, 0)?;

        if signature != 0x5a4d {
            // "MZ"
            return Err(ImageError::DosSignature { signature });
        }

        let nt = u32_at(raw, 0x3c)? as usize; // e_lfanew
        let signature = u32_at(raw, nt)?;

        if signature != 0x4550 {
            // "PE"
            return Err(ImageError::PeSignature { signature });
        }

        let machine = u16_at(raw, nt + 4)?;

        if machine != 0x8664 {
            // x86_64
            return Err(ImageError::Machine { machine });
        }

        let section_count = u16_at(raw, nt + 6)? as usize;
        let optional_size = u16_at(raw, nt + 20)?;
        let characteristics = u16_at(raw, nt + 22)?;
        let optional = nt + 24;
        let magic = u16_at(raw, optional)?;
        let directory_count = u32_at(raw, optional + 108)?;

        // 0x20b is PE32+, the 64 bit format
        if optional_size != 240 || magic != 0x20b || directory_count != 16 {
            return Err(ImageError::OptionalHeader {
                size: optional_size,
                magic,
                directories: directory_count,
            });
        }

        if characteristics & 0x2000 == 0 {
            // IMAGE_FILE_DLL
            return Err(ImageError::NotDll { characteristics });
        }

        let size = u32_at(raw, optional + 56)? as usize;
        let headers_size = u32_at(raw, optional + 60)? as usize;
        let sections_start = optional + 240;
        let sections_end = sections_start + section_count * 40;

        if size == 0
            || size > 512 * 1024 * 1024
            || headers_size > size
            || sections_end > headers_size
        {
            return Err(ImageError::Layout {
                image: size,
                headers: headers_size,
                sections_end,
            });
        }

        range(raw.len(), 0, headers_size)?;

        let entry = u32_at(raw, optional + 16)? as usize;

        if entry == 0 || entry >= size {
            return Err(ImageError::EntryPoint { rva: entry });
        }

        let mut directories = [Directory::default(); 16];

        for (index, directory) in directories.iter_mut().enumerate() {
            let rva = u32_at(raw, optional + 112 + index * 8)? as usize;
            let length = u32_at(raw, optional + 116 + index * 8)? as usize;

            // Entry 4 is the certificate table, which holds a file offset instead of an RVA
            if index != 4 && ((rva == 0) != (length == 0) || range(size, rva, length).is_err()) {
                return Err(ImageError::Directory {
                    index,
                    rva,
                    size: length,
                });
            }

            *directory = Directory { rva, size: length };
        }

        if directories[13].size != 0 {
            // IMAGE_DIRECTORY_ENTRY_DELAY_IMPORT
            return Err(ImageError::DelayImports);
        }

        let mut sections = Vec::with_capacity(section_count);

        for offset in (sections_start..sections_end).step_by(40) {
            let virtual_size = u32_at(raw, offset + 8)? as usize;
            let rva = u32_at(raw, offset + 12)? as usize;
            let raw_size = u32_at(raw, offset + 16)? as usize;
            let raw_offset = u32_at(raw, offset + 20)? as usize;
            let characteristics = u32_at(raw, offset + 36)?;

            let section_size = virtual_size.max(raw_size);

            range(size, rva, section_size)?;
            sections.push(Section {
                rva,
                size: section_size,
                raw_offset,
                raw_size,
                characteristics,
            });
        }

        Ok(Self {
            size,
            headers_size,
            preferred: u64_at(raw, optional + 24)?,
            entry,
            characteristics,
            directories,
            sections,
        })
    }
}

pub struct Image {
    pub headers: Headers,
    pub bytes: Vec<u8>,
}

pub struct Import {
    pub name: usize,
    pub symbols: Vec<(u64, usize)>,
}

impl Image {
    pub fn parse(raw: &[u8]) -> Result<Self, ImageError> {
        let headers = Headers::parse(raw)?;
        let mut bytes = vec![0; headers.size];

        bytes[..headers.headers_size].copy_from_slice(&raw[..headers.headers_size]);

        for section in &headers.sections {
            if section.raw_size != 0 {
                let source = range(raw.len(), section.raw_offset, section.raw_size)?;

                bytes[section.rva..section.rva + section.raw_size].copy_from_slice(&raw[source]);
            }
        }

        Ok(Self { headers, bytes })
    }

    pub fn string(&self, offset: usize) -> Result<&[u8], ImageError> {
        range(self.bytes.len(), offset, 1)?;

        let tail = &self.bytes[offset..];
        let length = tail
            .iter()
            .position(|&byte| byte == 0)
            .ok_or(ImageError::String { offset })?;

        Ok(&tail[..length])
    }

    pub fn imports(&self) -> Result<Vec<Import>, ImageError> {
        let directory = self.headers.directories[1]; // IMAGE_DIRECTORY_ENTRY_IMPORT
        let mut imports = Vec::new();

        if directory.size == 0 {
            return Ok(imports);
        }

        for position in (0..directory.size).step_by(20) {
            range(directory.size, position, 20)?;

            let offset = directory.rva + position;
            let name = u32_at(&self.bytes, offset + 12)? as usize;

            if name == 0 {
                return Ok(imports);
            }

            self.string(name)?;

            let iat = u32_at(&self.bytes, offset + 16)? as usize;
            let lookup = u32_at(&self.bytes, offset)? as usize;

            let lookup = if lookup == 0 { iat } else { lookup };

            if iat == 0 {
                return Err(ImageError::ImportAddressTable { offset });
            }

            let mut symbols = Vec::new();
            let mut position = 0;

            loop {
                let value = u64_at(&self.bytes, lookup + position)?;

                range(self.bytes.len(), iat + position, 8)?;

                if value == 0 {
                    break;
                }

                // The top bit marks an ordinal, otherwise skip the 2 byte hint before the name
                let symbol = if value & (1 << 63) != 0 {
                    value & 0xffff
                } else {
                    range(self.bytes.len(), value as usize, 3)?;
                    self.string(value as usize + 2)?;
                    value + 2
                };

                symbols.push((symbol | (value & (1 << 63)), iat + position));
                position += 8;
            }

            imports.push(Import { name, symbols });
        }

        Err(ImageError::ImportTable)
    }

    pub fn relocate(&mut self, base: u64) -> Result<(), ImageError> {
        let delta = base.wrapping_sub(self.headers.preferred);
        let directory = self.headers.directories[5]; // IMAGE_DIRECTORY_ENTRY_BASERELOC

        if delta == 0 {
            return Ok(());
        }

        if directory.size == 0 || self.headers.characteristics & 1 != 0 {
            // IMAGE_FILE_RELOCS_STRIPPED
            return Err(ImageError::MissingRelocations {
                preferred: self.headers.preferred,
                base,
            });
        }

        let mut position = 0;

        while position < directory.size {
            range(directory.size, position, 8)?;

            let offset = directory.rva + position;
            let page = u32_at(&self.bytes, offset)? as usize;
            let size = u32_at(&self.bytes, offset + 4)? as usize;

            if size < 8 || !size.is_multiple_of(2) {
                return Err(ImageError::RelocationBlock { offset, size });
            }

            range(directory.size, position, size)?;

            for entry in (offset + 8..offset + size).step_by(2) {
                let value = u16_at(&self.bytes, entry)?;
                // The top 4 bits are the type, the rest is the offset into the page
                let kind = value >> 12;
                let target = page + (value & 0xfff) as usize;

                match kind {
                    0 => {} // IMAGE_REL_BASED_ABSOLUTE, padding

                    10 => {
                        // IMAGE_REL_BASED_DIR64
                        let value = u64_at(&self.bytes, target)?.wrapping_add(delta);

                        self.bytes[target..target + 8].copy_from_slice(&value.to_le_bytes());
                    }

                    3 => {
                        // IMAGE_REL_BASED_HIGHLOW
                        let value = u32_at(&self.bytes, target)?.wrapping_add(delta as u32);

                        self.bytes[target..target + 4].copy_from_slice(&value.to_le_bytes());
                    }

                    _ => {
                        return Err(ImageError::RelocationType {
                            kind,
                            offset: entry,
                        });
                    }
                }
            }

            position += size;
        }

        Ok(())
    }

    pub fn runtime_exports(&self, base: u64) -> Result<(u64, u64), ImageError> {
        let limit = self.bytes.len().saturating_sub(24);

        for offset in 0..=limit {
            if self.bytes[offset..offset + 8] != EXPORTS_MAGIC {
                continue;
            }

            let initialize = u64_at(&self.bytes, offset + 8)?;
            let tls_array = u64_at(&self.bytes, offset + 16)?;

            self.backed(initialize, base)?;
            self.backed(tls_array, base)?;

            return Ok((initialize, tls_array));
        }

        Err(ImageError::MissingExports)
    }

    fn backed(&self, address: u64, base: u64) -> Result<(), ImageError> {
        let rva = address
            .checked_sub(base)
            .filter(|&rva| rva < self.bytes.len() as u64)
            .ok_or(ImageError::ExportAddress { address })? as usize;

        if !self
            .headers
            .sections
            .iter()
            .any(|section| rva >= section.rva && rva - section.rva < section.raw_size)
        {
            return Err(ImageError::ExportAddress { address });
        }

        Ok(())
    }

    pub fn exception_count(&self) -> Result<u32, ImageError> {
        let directory = self.headers.directories[3]; // IMAGE_DIRECTORY_ENTRY_EXCEPTION

        if !directory.size.is_multiple_of(12) {
            return Err(ImageError::ExceptionTable {
                size: directory.size,
            });
        }

        for offset in (directory.rva..directory.rva + directory.size).step_by(12) {
            let begin = u32_at(&self.bytes, offset)? as usize;
            let end = u32_at(&self.bytes, offset + 4)? as usize;
            let unwind = u32_at(&self.bytes, offset + 8)? as usize;

            if begin >= end || end > self.bytes.len() || unwind >= self.bytes.len() {
                return Err(ImageError::UnwindFunction {
                    offset,
                    begin,
                    end,
                    unwind,
                });
            }
        }

        Ok((directory.size / 12) as u32)
    }
}
