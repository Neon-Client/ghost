use bytemuck::Pod;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum IndexFormat {
    Uint16,
    Uint32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ByteWriter {
    bytes: Vec<u8>,
}

impl IndexFormat {
    pub const fn byte_size(self) -> u64 {
        match self {
            Self::Uint16 => 2,
            Self::Uint32 => 4,
        }
    }
}

impl ByteWriter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
        }
    }

    pub fn put<T: Pod>(&mut self, value: T) -> &mut Self {
        self.bytes.extend_from_slice(bytemuck::bytes_of(&value));
        self
    }

    pub fn put_slice<T: Pod>(&mut self, values: &[T]) -> &mut Self {
        self.bytes.extend_from_slice(bytemuck::cast_slice(values));
        self
    }

    pub fn align(&mut self, alignment: usize) -> &mut Self {
        if alignment <= 1 {
            return self;
        }

        let remainder = self.bytes.len() % alignment;

        if remainder == 0 {
            return self;
        }

        self.pad(alignment - remainder)
    }

    pub fn pad(&mut self, bytes: usize) -> &mut Self {
        self.bytes.resize(self.bytes.len() + bytes, 0);
        self
    }

    pub fn skip(&mut self, bytes: usize) -> &mut Self {
        self.pad(bytes)
    }

    pub fn position(&self) -> usize {
        self.bytes.len()
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn clear(&mut self) {
        self.bytes.clear();
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}
