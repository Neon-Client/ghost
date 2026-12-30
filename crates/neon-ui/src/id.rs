use std::hash::{Hash, Hasher};

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub struct Id(u64);

struct Fnv(u64);

impl Id {
    pub fn new(source: impl Hash) -> Self {
        let mut hasher = Fnv(OFFSET);

        source.hash(&mut hasher);
        Self(hasher.finish())
    }

    pub fn with(self, source: impl Hash) -> Self {
        let mut hasher = Fnv(self.0);

        source.hash(&mut hasher);
        Self(hasher.finish())
    }
}

impl Hasher for Fnv {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 = (self.0 ^ u64::from(*byte)).wrapping_mul(PRIME);
        }
    }
}
