#![allow(clippy::result_large_err, clippy::type_complexity)]

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

use jni::Env;
use neon_sdk::{AppliedAccount, GameTick, Minecraft};
use neon_ui::Image;
use parking_lot::Mutex;

use crate::ui::notifications;

mod auth;
mod cookies;
mod crypto;
mod error;
mod heads;
mod model;
mod store;

use auth::DeviceCode;
pub use cookies::{DroppedCookies, cookie_header, deliver_drop, pick_file, take_drop};
use error::{AuthError, StoreError};
pub use model::LoginKind;
use model::{Account, offline_uuid};

#[derive(Clone)]
pub struct AccountView {
    pub id: u64,
    pub name: String,
    pub kind: LoginKind,
    pub head: Option<Image>,
    pub needs_reauth: bool,
    pub switching: bool,
}

pub struct Snapshot {
    pub accounts: Vec<AccountView>,
    pub active: Option<u64>,
}

#[derive(Clone)]
pub enum AuthPhase {
    Idle,
    Starting,
    AwaitingCode {
        user_code: String,
        verification_uri: String,
    },
    Error(String),
}

struct Manager {
    accounts: Vec<Account>,
    active: Option<u64>,
    next_id: u64,
    pending: Option<Switch>,
    switching: Option<u64>,
}

struct Switch {
    id: u64,
    applied: AppliedAccount,
}

struct Auth {
    kind: Option<LoginKind>,
    phase: AuthPhase,
    cancel: Option<Arc<AtomicBool>>,
}

static MANAGER: Mutex<Manager> = Mutex::new(Manager {
    accounts: Vec::new(),
    active: None,
    next_id: 1,
    pending: None,
    switching: None,
});

static AUTH: Mutex<Auth> = Mutex::new(Auth {
    kind: None,
    phase: AuthPhase::Idle,
    cancel: None,
});

pub fn load() {
    match store::load() {
        Ok(accounts) => {
            let mut manager = MANAGER.lock();

            manager.next_id = accounts
                .iter()
                .map(|account| account.id)
                .max()
                .unwrap_or_default()
                + 1;
            manager.accounts = accounts;

            log::debug!("Loaded {} saved account(s)", manager.accounts.len());
        }

        Err(error) => {
            log::error!("Cannot load accounts: {error} ({error:?})");
            notifications::error("Accounts", "Could not read the saved accounts");

            if !matches!(
                error,
                StoreError::Key { .. } | StoreError::NoDirectory { .. }
            ) {
                keep_unreadable();
            }
        }
    }
}

fn keep_unreadable() {
    match store::set_aside() {
        Ok(kept) => log::warn!("Kept the unreadable accounts file as {}", kept.display()),
        Err(error) => log::error!("Cannot keep the accounts file: {error} ({error:?})"),
    }
}

fn persist(manager: &Manager) {
    if let Err(error) = store::save(&manager.accounts) {
        log::error!("Cannot save accounts: {error} ({error:?})");
        notifications::error("Accounts", "Could not save to disk");
    }
}

pub fn snapshot() -> Snapshot {
    let manager = MANAGER.lock();

    Snapshot {
        accounts: manager
            .accounts
            .iter()
            .map(|account| AccountView {
                id: account.id,
                name: account.name.clone(),
                kind: account.kind,
                head: heads::get(&account.uuid, &account.name, account.online),
                needs_reauth: account.needs_reauth,
                switching: manager.switching == Some(account.id),
            })
            .collect(),
        active: manager.active,
    }
}

pub fn auth_phase() -> AuthPhase {
    AUTH.lock().phase.clone()
}

pub fn auth_kind() -> Option<LoginKind> {
    AUTH.lock().kind
}

pub fn is_busy() -> bool {
    matches!(
        AUTH.lock().phase,
        AuthPhase::Starting | AuthPhase::AwaitingCode { .. }
    )
}

pub fn select(id: u64) {
    let mut manager = MANAGER.lock();

    let Some(account) = manager.accounts.iter().find(|account| account.id == id) else {
        return;
    };

    if !account.is_expired() {
        let applied = account.applied();

        manager.queue(id, applied);

        return;
    }

    if manager.switching == Some(id) {
        return;
    }

    if account.refresh_token.is_empty() {
        manager.require_sign_in(id);

        drop(manager);
        notifications::error("Accounts", "This sign-in expired, sign in again");

        return;
    }

    let refresh_token = account.refresh_token.clone();

    manager.pending = None;
    manager.switching = Some(id);

    drop(manager);
    thread::spawn(move || renew(id, &refresh_token));
}

fn renew(id: u64, refresh_token: &str) {
    let result = auth::refresh(refresh_token, &AtomicBool::new(false));

    let mut manager = MANAGER.lock();

    let still_wanted = manager.switching == Some(id);

    if still_wanted {
        manager.switching = None;
    }

    match result {
        Ok(mut renewed) => {
            let Some(saved) = manager.accounts.iter_mut().find(|account| account.id == id) else {
                return;
            };

            if renewed.refresh_token.is_empty() {
                renewed.refresh_token = refresh_token.to_owned();
            }

            renewed.id = id;
            *saved = renewed;

            let applied = saved.applied();

            persist(&manager);

            if still_wanted {
                manager.queue(id, applied);
            }
        }

        Err(error) => {
            log::warn!("Cannot renew the sign-in: {error} ({error:?})");

            let expired = matches!(error, AuthError::RefreshRejected);

            if expired {
                manager.require_sign_in(id);
            }

            drop(manager);

            if still_wanted {
                notifications::error(
                    "Accounts",
                    if expired {
                        "This sign-in expired, sign in again"
                    } else {
                        "Could not renew the sign-in, try again"
                    },
                );
            }
        }
    }
}

impl Manager {
    fn queue(&mut self, id: u64, applied: AppliedAccount) {
        self.switching = Some(id);
        self.pending = Some(Switch { id, applied });
    }

    fn require_sign_in(&mut self, id: u64) {
        if let Some(account) = self.accounts.iter_mut().find(|account| account.id == id) {
            account.needs_reauth = true;
        }

        persist(self);
    }
}

pub fn remove(id: u64) {
    let mut manager = MANAGER.lock();

    if let Some(removed) = manager.accounts.iter().find(|account| account.id == id) {
        heads::evict(&removed.uuid);
    }

    manager.accounts.retain(|account| account.id != id);

    if manager.active == Some(id) {
        manager.active = None;
    }

    if manager.switching == Some(id) {
        manager.switching = None;
        manager.pending = None;
    }

    persist(&manager);
}

pub fn is_valid_name(name: &str) -> bool {
    const MAX_NAME_LENGTH: usize = 16;

    (1..=MAX_NAME_LENGTH).contains(&name.chars().count())
        && name.chars().all(|character| character.is_ascii_graphic())
}

pub fn add_offline(name: &str) {
    let name = name.trim();

    if !is_valid_name(name) {
        notifications::error("Accounts", "Use 1 to 16 characters without spaces");

        return;
    }

    let account = Account {
        id: 0,
        name: name.to_owned(),
        uuid: offline_uuid(name),
        kind: LoginKind::Offline,
        online: false,
        access_token: String::new(),
        refresh_token: String::new(),
        expires_at: 0,
        needs_reauth: false,
    };

    store_account(account);
}

fn store_account(mut account: Account) {
    let mut manager = MANAGER.lock();

    let id = if let Some(existing) = manager
        .accounts
        .iter_mut()
        .find(|candidate| candidate.uuid == account.uuid)
    {
        account.id = existing.id;
        *existing = account;
        existing.id
    } else {
        account.id = manager.next_id;
        manager.next_id += 1;

        let id = account.id;

        manager.accounts.push(account);
        id
    };

    let applied = manager
        .accounts
        .iter()
        .find(|account| account.id == id)
        .map(Account::applied);

    if let Some(applied) = applied {
        manager.queue(id, applied);
    }

    persist(&manager);
}

pub fn cancel_auth() {
    let mut auth = AUTH.lock();

    if let Some(flag) = &auth.cancel {
        flag.store(true, Ordering::SeqCst);
    }

    auth.phase = AuthPhase::Idle;
    auth.kind = None;
}

fn begin(
    kind: LoginKind,
    run: impl FnOnce(&dyn Fn(DeviceCode), &AtomicBool) -> Result<Account, AuthError> + Send + 'static,
) {
    let cancel = Arc::new(AtomicBool::new(false));

    {
        let mut auth = AUTH.lock();

        if matches!(
            auth.phase,
            AuthPhase::Starting | AuthPhase::AwaitingCode { .. }
        ) {
            return;
        }

        auth.kind = Some(kind);
        auth.phase = AuthPhase::Starting;
        auth.cancel = Some(cancel.clone());
    }

    thread::spawn(move || {
        let on_code = |code: DeviceCode| {
            if cancel.load(Ordering::SeqCst) {
                return;
            }

            let mut auth = AUTH.lock();

            auth.phase = AuthPhase::AwaitingCode {
                user_code: code.user_code,
                verification_uri: code.verification_uri,
            };
        };

        let result = run(&on_code, &cancel);

        if cancel.load(Ordering::SeqCst) {
            return;
        }

        match result {
            Ok(account) => {
                let name = account.name.clone();

                store_account(account);

                let mut auth = AUTH.lock();

                auth.phase = AuthPhase::Idle;
                auth.kind = None;

                drop(auth);
                notifications::success("Accounts", format!("Added {name}"));
            }

            Err(error) => {
                log::warn!("Account sign-in failed: {error}");

                let message = error.to_string();
                let mut auth = AUTH.lock();

                auth.phase = AuthPhase::Error(message);
            }
        }
    });
}

pub fn begin_microsoft() {
    begin(LoginKind::Microsoft, |on_code, cancel| {
        auth::run_microsoft(on_code, cancel)
    });
}

pub fn open_sign_in() {
    let AuthPhase::AwaitingCode {
        user_code,
        verification_uri,
    } = auth_phase()
    else {
        return;
    };

    thread::spawn(move || {
        if let Err(error) = open::that_detached(format!("{verification_uri}?otc={user_code}")) {
            log::warn!("Cannot open the browser: {error} ({error:?})");
            notifications::error(
                "Accounts",
                "Could not open the browser, copy the link instead",
            );
        }
    });
}

pub fn begin_cookie(cookies: String) {
    begin(LoginKind::Cookie, move |_, cancel| {
        auth::run_cookie(&cookies, cancel)
    });
}

pub fn install(env: &mut Env) -> Result<(), neon_sdk::SdkError> {
    neon_sdk::on::<GameTick, _>(env, |env, _| {
        let Some(Switch { id, applied }) = MANAGER.lock().pending.take() else {
            return Ok(());
        };

        let result =
            Minecraft::get(env).and_then(|minecraft| minecraft.apply_account(env, &applied));

        let mut manager = MANAGER.lock();

        if manager.switching == Some(id) && manager.pending.is_none() {
            manager.switching = None;
        }

        if result.is_ok() {
            manager.active = Some(id);
        }

        drop(manager);

        match result {
            Ok(()) => {
                notifications::success("Accounts", format!("Now using {}", applied.name));
            }

            Err(error) => {
                log::error!("Cannot apply account: {error} ({error:?})");
                notifications::error("Accounts", "Could not switch in game");
            }
        }

        Ok(())
    })
}
