use jni::Env;

use crate::{Bed, Handle, SdkError, backend};

pub struct Chunk(Handle);

impl Chunk {
    pub(super) fn new(handle: Handle) -> Self {
        Self(handle)
    }

    pub fn beds(&self, env: &mut Env) -> Result<Vec<Bed>, SdkError> {
        backend()?.chunk_beds(env, &self.0)
    }
}
