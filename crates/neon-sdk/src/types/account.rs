use std::fmt;

#[derive(Clone)]
pub struct AppliedAccount {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub online: bool,
}

impl fmt::Debug for AppliedAccount {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AppliedAccount")
            .field("name", &self.name)
            .field("uuid", &self.uuid)
            .field("access_token", &Redacted(self.access_token.is_empty()))
            .field("online", &self.online)
            .finish()
    }
}

struct Redacted(bool);

impl fmt::Debug for Redacted {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(if self.0 { "<empty>" } else { "<redacted>" })
    }
}
