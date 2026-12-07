use std::sync::atomic::{AtomicBool, Ordering};

use anyhow::{Context, Result};

use crate::session_store::{open, platform, seal};

/// A Mac keeps its secrets in sealed files. It ties the right to read a
/// Keychain entry to the signature of the binary, and an app built by hand is
/// signed only ad hoc, so every new build asked for the password of the login
/// keychain. Windows, Linux and the phones use their credential store.
const FILES_BY_DEFAULT: bool = cfg!(macos);

/// When set, every store keeps its secret in a sealed file. Also for tests
/// and for a tool that runs where the credential store of the system must not
/// be asked, like a build machine with no user logged in.
static FILES_ONLY: AtomicBool = AtomicBool::new(FILES_BY_DEFAULT);

/// The session list of `SessionStore` stays in its sealed file on every
/// desktop, only a phone keeps it in the credential store.
#[cfg(feature = "keychain")]
const SESSIONS_IN_FILES_BY_DEFAULT: bool = cfg!(not(mobile));

/// When set, the session list stays in its sealed file.
#[cfg(feature = "keychain")]
static SESSIONS_IN_FILES: AtomicBool = AtomicBool::new(SESSIONS_IN_FILES_BY_DEFAULT);

/// One secret of this app on this device under a name, like the refresh token
/// of an account.
///
/// With the `keychain` feature it lives in the credential store of the
/// system, other apps do not get it from there: the Keychain on iOS, the
/// Keystore on Android, the Credential Manager on Windows and the Secret
/// Service on Linux. A Linux with no Secret Service gives an error on every
/// call, a secret never falls back to a file there. On a Mac, in a browser,
/// and without the feature it is a file sealed like the session of
/// `SessionStore`.
pub struct SecretStore {
    name:        &'static str,
    #[cfg(all(feature = "keychain", target_os = "ios"))]
    shared:      bool,
    #[cfg(all(feature = "keychain", any(target_os = "ios", target_os = "tvos")))]
    device_only: bool,
}

impl SecretStore {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            #[cfg(all(feature = "keychain", target_os = "ios"))]
            shared: false,
            #[cfg(all(feature = "keychain", any(target_os = "ios", target_os = "tvos")))]
            device_only: false,
        }
    }

    /// A secret that never leaves this device. On iOS and tvOS the Keychain
    /// leaves it out of a backup that goes to another device, so a copied
    /// phone holds none of it. Elsewhere it is the same as `new`.
    #[cfg(feature = "keychain")]
    pub(crate) const fn device_only(name: &'static str) -> Self {
        Self {
            name,
            #[cfg(all(feature = "keychain", target_os = "ios"))]
            shared: false,
            #[cfg(all(feature = "keychain", any(target_os = "ios", target_os = "tvos")))]
            device_only: true,
        }
    }

    /// Secrets go to the credential store of the system and not to sealed
    /// files. A store that is missing gives its error on the first call.
    #[cfg(feature = "keychain")]
    pub(crate) fn in_credential_store() -> bool {
        cfg!(not_wasm) && !FILES_ONLY.load(Ordering::SeqCst)
    }

    /// The session list of `SessionStore` goes to the credential store, on
    /// a phone only.
    #[cfg(feature = "keychain")]
    pub(crate) fn sessions_in_credential_store() -> bool {
        Self::in_credential_store() && !SESSIONS_IN_FILES.load(Ordering::SeqCst)
    }

    /// A secret the widget extension of the app reads too. On iOS it goes into
    /// the keychain group of the `[widget]` table of `hilen.toml`, under the
    /// service `hilen-shared` and the name as the account, readable after the
    /// first unlock, so a widget reads it while the phone is locked. Elsewhere
    /// it is the same as `new`.
    pub const fn shared(name: &'static str) -> Self {
        Self {
            name,
            #[cfg(all(feature = "keychain", target_os = "ios"))]
            shared: true,
            #[cfg(all(feature = "keychain", any(target_os = "ios", target_os = "tvos")))]
            device_only: false,
        }
    }

    /// The name secrets are filed under in the credential store of the
    /// system. `hilen` sets it to the project name of the app.
    #[cfg(not_wasm)]
    pub fn set_service(service: impl ToString) {
        #[cfg(feature = "keychain")]
        keychain::set_service(service.to_string());
        #[cfg(not(feature = "keychain"))]
        let _ = service.to_string();
    }

    /// From now on every store keeps its secret in a sealed file.
    pub fn keep_in_files() {
        FILES_ONLY.store(true, Ordering::SeqCst);
    }

    /// From now on the secrets go to the credential store, a mock in memory
    /// in a test.
    #[cfg(all(test, feature = "keychain"))]
    pub(crate) fn use_credential_store() {
        FILES_ONLY.store(false, Ordering::SeqCst);
        SESSIONS_IN_FILES.store(false, Ordering::SeqCst);
    }

    /// `None` when nothing is stored, and when a sealed file does not open
    /// with the key of this build. An error when the place of the secret
    /// does not answer, like a Linux with no Secret Service. A sealed file
    /// that an older engine wrote on this system moves into the credential
    /// store here.
    pub fn load(&self) -> Result<Option<String>> {
        self.read()
            .with_context(|| format!("the secret {} could not be read", self.name))
            .inspect_err(|error| log::error!("{error:#}"))
    }

    pub fn save(&self, secret: &str) -> Result<()> {
        self.write(secret)
            .with_context(|| format!("the secret {} could not be saved", self.name))
            .inspect_err(|error| log::error!("{error:#}"))
    }

    /// Clearing what is not there is fine.
    pub fn clear(&self) -> Result<()> {
        self.remove()
            .with_context(|| format!("the secret {} could not be cleared", self.name))
            .inspect_err(|error| log::error!("{error:#}"))
    }

    fn read(&self) -> Result<Option<String>> {
        #[cfg(all(feature = "keychain", not_wasm))]
        if let Some(entry) = self.entry()? {
            // The store is asked first, one that does not answer gives its
            // error and never the file.
            let kept = keychain::get(&entry)?;
            return Ok(self.move_file_in(&entry)?.or(kept));
        }

        self.read_file()
    }

    fn write(&self, secret: &str) -> Result<()> {
        #[cfg(all(feature = "keychain", not_wasm))]
        if let Some(entry) = self.entry()? {
            keychain::set(&entry, secret)?;
            // A file that could not move in must not come back after a clear.
            return platform::remove(&self.file());
        }

        platform::write(&self.file(), &seal(secret)?)
    }

    fn remove(&self) -> Result<()> {
        #[cfg(all(feature = "keychain", not_wasm))]
        if let Some(entry) = self.entry()? {
            keychain::delete(&entry)?;
        }

        platform::remove(&self.file())
    }

    fn file(&self) -> String {
        format!("{}.secret", self.name)
    }

    /// A file sealed with the key of another build does not open. The user
    /// then signs in again, as with a file from another machine.
    fn read_file(&self) -> Result<Option<String>> {
        let Some(sealed) = platform::read(&self.file())? else {
            return Ok(None);
        };
        match open(&sealed) {
            Ok(secret) => Ok(Some(secret)),
            Err(error) => {
                log::warn!(
                    "the sealed file of the secret {} does not open with the key of this build: {error}",
                    self.name
                );
                Ok(None)
            }
        }
    }

    /// A sealed file next to the store is newer than what the store holds,
    /// every write into the store deletes it. It is the file of an engine
    /// that kept this secret in a file on this system, or one the store did
    /// not take before. It goes into the store and is deleted. When the store
    /// does not take it, the file stays and is read again next time.
    #[cfg(all(feature = "keychain", not_wasm))]
    fn move_file_in(&self, entry: &keyring_core::Entry) -> Result<Option<String>> {
        let Some(secret) = self.read_file()? else {
            return Ok(None);
        };
        if let Err(error) = keychain::set(entry, &secret) {
            log::warn!("the secret {} stays in its sealed file: {error:#}", self.name);
            return Ok(Some(secret));
        }
        platform::remove(&self.file())?;
        log::info!(
            "the secret {} moved from its sealed file into the credential store",
            self.name
        );
        Ok(Some(secret))
    }

    /// `None` when the secret lives in a sealed file.
    #[cfg(all(feature = "keychain", not_wasm))]
    fn entry(&self) -> Result<Option<keyring_core::Entry>> {
        if FILES_ONLY.load(Ordering::SeqCst) {
            return Ok(None);
        }
        #[cfg(target_os = "ios")]
        if self.shared {
            return keychain::shared_entry(self.name).map(Some);
        }
        #[cfg(any(target_os = "ios", target_os = "tvos"))]
        if self.device_only {
            return keychain::device_only_entry(self.name).map(Some);
        }
        keychain::entry(self.name).map(Some)
    }
}

#[cfg(all(feature = "keychain", not_wasm))]
mod keychain {
    #[cfg(any(target_os = "ios", target_os = "tvos", target_os = "windows"))]
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex, PoisonError};

    #[cfg(any(target_os = "macos", target_os = "ios"))]
    use anyhow::bail;
    use anyhow::{Error as AnyError, Result, anyhow};
    #[cfg(any(not(target_os = "macos"), test))]
    use keyring_core::set_default_store;
    use keyring_core::{Entry, Error};

    static SERVICE: Mutex<Option<String>> = Mutex::new(None);

    /// Set by a test before the first secret that wants the real store of
    /// the system, every other test gets a mock in memory.
    #[cfg(test)]
    pub(super) static REAL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    /// The mock store of a test.
    #[cfg(test)]
    fn mock() -> bool {
        !REAL.load(std::sync::atomic::Ordering::SeqCst)
    }

    pub(super) fn set_service(service: String) {
        *SERVICE.lock().unwrap_or_else(PoisonError::into_inner) = Some(service);
    }

    fn service(name: &str) -> Result<String> {
        SERVICE.lock().unwrap_or_else(PoisonError::into_inner).clone().ok_or_else(|| {
            anyhow!("no service name for the secret {name}, call SecretStore::set_service first")
        })
    }

    /// The store of this system becomes the default of keyring-core.
    fn set_store() -> Result<()> {
        // A test asks for the real store only when it says so, a build
        // machine may have none or show a dialog.
        #[cfg(test)]
        if mock() {
            set_default_store(keyring_core::mock::Store::new()?);
            return Ok(());
        }

        #[cfg(target_os = "macos")]
        bail!("a Mac keeps its secrets in sealed files");

        #[cfg(any(target_os = "ios", target_os = "tvos"))]
        let store = keyring_store_apple::protected::Store::new()?;
        #[cfg(target_os = "android")]
        let store = keyring_store_android::Store::new()?;
        #[cfg(target_os = "windows")]
        let store = keyring_store_windows::Store::new()?;
        #[cfg(target_os = "linux")]
        let store = keyring_store_secret_service::Store::new().map_err(|error| {
            anyhow!(
                "no Secret Service, org.freedesktop.secrets on the D-Bus session bus, install one like \
                 gnome-keyring: {error}"
            )
        })?;

        #[cfg(not(target_os = "macos"))]
        set_default_store(store);
        #[cfg(not(target_os = "macos"))]
        Ok(())
    }

    /// The store is set once per run. Its error, like no Secret Service on
    /// Linux, is kept and every call gives it.
    fn started() -> Result<()> {
        static STARTED: LazyLock<Result<(), String>> = LazyLock::new(|| {
            set_store()
                .inspect(|()| log::info!("secrets go to the credential store of the system"))
                .map_err(|error| format!("no credential store on this system: {error:#}"))
        });
        STARTED.clone().map_err(AnyError::msg)
    }

    /// Windows keeps the credential on this computer, it never roams with the
    /// profile of the user to another one, like the sealed file whose key
    /// holds the id of this machine. The mock store takes no modifiers.
    #[cfg(target_os = "windows")]
    fn modifiers() -> HashMap<&'static str, &'static str> {
        #[cfg(test)]
        if mock() {
            return HashMap::new();
        }
        HashMap::from([("persistence", "Local")])
    }

    pub(super) fn entry(name: &str) -> Result<Entry> {
        started()?;
        let service = service(name)?;
        #[cfg(target_os = "windows")]
        let entry = Entry::new_with_modifiers(&service, name, &modifiers());
        #[cfg(not(target_os = "windows"))]
        let entry = Entry::new(&service, name);
        entry.map_err(|error| anyhow!("no credential store entry: {error}"))
    }

    /// The service of every shared secret, the Swift of an app asks for it.
    #[cfg(target_os = "ios")]
    const SHARED_SERVICE: &str = "hilen-shared";
    /// The `Info.plist` key `hilen-mobile` writes the keychain group into.
    #[cfg(target_os = "ios")]
    const GROUP_KEY: &str = "HilenKeychainGroup";

    #[cfg(target_os = "ios")]
    pub(super) fn shared_entry(name: &str) -> Result<Entry> {
        use std::sync::Arc;

        use keyring_core::api::CredentialStoreApi;
        use keyring_store_apple::protected::Store;
        use objc2_foundation::{NSBundle, NSString};

        static STORE: LazyLock<Option<Arc<Store>>> = LazyLock::new(|| {
            let group = NSBundle::mainBundle()
                .objectForInfoDictionaryKey(&NSString::from_str(GROUP_KEY))
                .and_then(|value| value.downcast::<NSString>().ok())
                .map(|value| value.to_string());
            let Some(group) = group else {
                log::error!(
                    "the app has no {GROUP_KEY}, a shared secret needs the [widget] table in hilen.toml"
                );
                return None;
            };
            log::info!("shared secrets go into the keychain group {group}");
            Store::new_with_configuration(&HashMap::from([("access-group", group.as_str())]))
                .inspect_err(|error| log::error!("no keychain store for the group {group}: {error}"))
                .ok()
        });

        let Some(store) = STORE.as_ref() else {
            bail!("no keychain store for shared secrets, the log of the start says why");
        };
        store
            .build(
                SHARED_SERVICE,
                name,
                Some(&HashMap::from([("access-policy", "AfterFirstUnlock")])),
            )
            .map_err(|error| anyhow!("no shared keychain entry: {error}"))
    }

    /// An entry the Keychain keeps on this device only, readable after the
    /// first unlock, so a request of the app in the background still has it.
    #[cfg(any(target_os = "ios", target_os = "tvos"))]
    pub(super) fn device_only_entry(name: &str) -> Result<Entry> {
        started()?;
        let service = service(name)?;
        Entry::new_with_modifiers(
            &service,
            name,
            &HashMap::from([("access-policy", "AfterFirstUnlockThisDeviceOnly")]),
        )
        .map_err(|error| anyhow!("no credential store entry: {error}"))
    }

    pub(super) fn get(entry: &Entry) -> Result<Option<String>> {
        match entry.get_password() {
            Ok(secret) => Ok(Some(secret)),
            Err(Error::NoEntry) => Ok(None),
            Err(error) => Err(anyhow!("the credential store did not give it: {error}")),
        }
    }

    /// Windows keeps at most 2560 bytes in 1 credential and writes a password
    /// as UTF-16, so a secret there holds up to 1280 letters.
    pub(super) fn set(entry: &Entry, secret: &str) -> Result<()> {
        entry
            .set_password(secret)
            .map_err(|error| anyhow!("the credential store did not take it: {error}"))
    }

    pub(super) fn delete(entry: &Entry) -> Result<()> {
        match entry.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(error) => Err(anyhow!("the credential store did not drop it: {error}")),
        }
    }
}

#[cfg(all(test, not_wasm))]
mod test {
    use std::env::temp_dir;

    use anyhow::Result;
    use serial_test::serial;

    use super::SecretStore;
    use crate::{SessionStore, session_store::platform};

    static STORE: SecretStore = SecretStore::new("test-account");
    const FILE: &str = "test-account.secret";

    fn use_files() {
        SessionStore::set_root(temp_dir().join("hilen-secret-test"));
        SecretStore::keep_in_files();
    }

    #[test]
    #[serial]
    fn save_load_clear() -> Result<()> {
        use_files();

        STORE.clear()?;
        assert_eq!(STORE.load()?, None);

        STORE.save("secret one")?;
        assert_eq!(STORE.load()?.as_deref(), Some("secret one"));

        STORE.save("secret two")?;
        assert_eq!(STORE.load()?.as_deref(), Some("secret two"));

        STORE.clear()?;
        assert_eq!(STORE.load()?, None);
        STORE.clear()
    }

    #[test]
    #[serial]
    fn a_secret_is_not_on_disk_as_text_and_not_in_the_session_file() -> Result<()> {
        use_files();
        SessionStore::clear()?;

        STORE.save("a very recognizable secret")?;
        let bytes = platform::read(FILE)?.expect("the file was just written");
        assert!(!String::from_utf8_lossy(&bytes).contains("recognizable"));
        assert_eq!(SessionStore::load(), None);

        STORE.clear()
    }

    /// A file sealed by a build with another key reads as nothing, the user
    /// signs in again.
    #[test]
    #[serial]
    fn a_file_of_another_key_reads_as_nothing() -> Result<()> {
        use_files();
        platform::write(FILE, b"not sealed by this key at all")?;
        assert_eq!(STORE.load()?, None);
        STORE.clear()
    }

    /// The mock store in memory, with the sealed files in a folder of their
    /// own.
    #[cfg(feature = "keychain")]
    fn use_store(folder: &str) -> Result<()> {
        SessionStore::set_root(temp_dir().join(folder));
        SecretStore::set_service("hilen-session-test");
        SecretStore::use_credential_store();
        STORE.clear()?;
        assert_eq!(platform::read(FILE)?, None);
        Ok(())
    }

    /// The next call on the mock entry of `STORE` fails.
    #[cfg(feature = "keychain")]
    fn fail_next_store_call() -> Result<()> {
        use keyring_core::{Entry, Error, mock::Cred};

        let entry = Entry::new("hilen-session-test", "test-account")?;
        let mock: &Cred = entry.as_any().downcast_ref().expect("the store of a test is the mock");
        mock.set_error(Error::NoStorageAccess("the store is locked".into()));
        Ok(())
    }

    /// A secret on Windows and Linux never sits in a file that the public
    /// development key may seal.
    #[cfg(all(feature = "keychain", not(macos)))]
    #[test]
    #[serial]
    fn windows_and_linux_keep_a_secret_in_the_credential_store() -> Result<()> {
        use std::sync::atomic::Ordering;

        super::FILES_ONLY.store(super::FILES_BY_DEFAULT, Ordering::SeqCst);
        SessionStore::set_root(temp_dir().join("hilen-secret-test-store"));
        SecretStore::set_service("hilen-session-test");
        assert!(SecretStore::in_credential_store());
        STORE.clear()?;

        STORE.save("kept in the store")?;
        assert_eq!(platform::read(FILE)?, None, "no file is written");
        assert_eq!(STORE.load()?.as_deref(), Some("kept in the store"));

        STORE.clear()?;
        assert_eq!(STORE.load()?, None);
        Ok(())
    }

    /// The session list stays in its sealed file on Windows and Linux, only
    /// a `SecretStore` of an app goes to the store there.
    #[cfg(all(feature = "keychain", not(mobile)))]
    #[test]
    #[serial]
    fn a_desktop_keeps_the_session_list_in_its_sealed_file() -> Result<()> {
        use std::sync::atomic::Ordering;

        super::FILES_ONLY.store(super::FILES_BY_DEFAULT, Ordering::SeqCst);
        super::SESSIONS_IN_FILES.store(super::SESSIONS_IN_FILES_BY_DEFAULT, Ordering::SeqCst);
        SessionStore::set_root(temp_dir().join("hilen-secret-test-sessions"));
        SecretStore::set_service("hilen-session-test");
        assert!(!SecretStore::sessions_in_credential_store());

        SessionStore::clear()?;
        SessionStore::add(
            "a session token",
            crate::LoginUser {
                id:      "ann".to_owned(),
                email:   "ann@example.com".to_owned(),
                name:    "Ann".to_owned(),
                picture: None,
            },
        )?;
        assert!(
            platform::read("session.bin")?.is_some(),
            "the list is in its sealed file"
        );
        assert_eq!(SessionStore::load().as_deref(), Some("a session token"));
        SessionStore::clear()?;
        assert_eq!(platform::read("session.bin")?, None);
        Ok(())
    }

    /// A refresh token of an older engine is in a sealed file. It moves into
    /// the store at the first read and the file is gone, so nothing is lost.
    /// An entry that an engine of a short time with stores on desktop left
    /// behind is older than the file and gives way.
    #[cfg(feature = "keychain")]
    #[test]
    #[serial]
    fn an_old_sealed_file_moves_into_the_credential_store() -> Result<()> {
        use_store("hilen-secret-test-move")?;
        STORE.save("a stale token")?;
        platform::write(FILE, &super::seal("an old refresh token")?)?;

        assert_eq!(STORE.load()?.as_deref(), Some("an old refresh token"));
        assert_eq!(platform::read(FILE)?, None, "the file is gone after the move");
        assert_eq!(
            STORE.load()?.as_deref(),
            Some("an old refresh token"),
            "the store has it"
        );

        STORE.clear()?;
        assert_eq!(STORE.load()?, None);
        Ok(())
    }

    /// A file that does not open is not lost by a read, a later save takes
    /// its place.
    #[cfg(feature = "keychain")]
    #[test]
    #[serial]
    fn an_old_file_that_does_not_open_stays_until_a_save() -> Result<()> {
        use_store("hilen-secret-test-broken")?;
        platform::write(FILE, b"not sealed by this key at all")?;

        assert_eq!(STORE.load()?, None);
        assert!(platform::read(FILE)?.is_some(), "the read leaves the file");

        STORE.save("a new secret")?;
        assert_eq!(platform::read(FILE)?, None);
        assert_eq!(STORE.load()?.as_deref(), Some("a new secret"));
        STORE.clear()
    }

    /// A store that does not answer gives an error. The secret never comes
    /// from a sealed file then and never goes to one.
    #[cfg(feature = "keychain")]
    #[test]
    #[serial]
    fn a_store_that_fails_gives_an_error_and_no_file() -> Result<()> {
        use_store("hilen-secret-test-fails")?;

        fail_next_store_call()?;
        let error = STORE.save("a secret").expect_err("the store failed");
        assert!(format!("{error:#}").contains("the secret test-account could not be saved"));
        assert_eq!(platform::read(FILE)?, None, "no file in place of the store");

        platform::write(FILE, &super::seal("an old secret")?)?;
        fail_next_store_call()?;
        STORE.load().expect_err("the store failed");
        assert!(
            platform::read(FILE)?.is_some(),
            "the old file waits for a store that answers"
        );

        fail_next_store_call()?;
        STORE.clear().expect_err("the store failed");

        assert_eq!(STORE.load()?.as_deref(), Some("an old secret"));
        assert_eq!(platform::read(FILE)?, None);
        STORE.clear()
    }

    /// The real store of the system, not the mock. Run it alone on a Windows
    /// or on a Linux with a Secret Service, like gnome-keyring:
    /// `cargo test -p hilen-session --features keychain -- --ignored --exact
    /// secret_store::test::the_store_of_this_system_keeps_a_secret`
    #[cfg(all(feature = "keychain", any(linux, win)))]
    #[test]
    #[ignore = "asks the credential store of this machine"]
    #[serial]
    fn the_store_of_this_system_keeps_a_secret() -> Result<()> {
        use std::sync::atomic::Ordering;

        super::keychain::REAL.store(true, Ordering::SeqCst);
        use_store("hilen-secret-test-real")?;
        let vendor = keyring_core::get_default_store().map(|store| store.vendor());
        assert!(
            vendor.as_ref().is_some_and(|vendor| !vendor.starts_with("Mock")),
            "the real store, not {vendor:?}"
        );

        platform::write(FILE, &super::seal("an old secret")?)?;
        assert_eq!(STORE.load()?.as_deref(), Some("an old secret"));
        assert_eq!(platform::read(FILE)?, None);

        STORE.save("a new secret")?;
        assert_eq!(STORE.load()?.as_deref(), Some("a new secret"));
        assert_eq!(platform::read(FILE)?, None);

        STORE.clear()?;
        assert_eq!(STORE.load()?, None);
        Ok(())
    }

    /// No silent fallback. Run it alone where no Secret Service answers,
    /// like a WSL with no gnome-keyring, or with
    /// `DBUS_SESSION_BUS_ADDRESS=unix:path=/nowhere`:
    /// `cargo test -p hilen-session --features keychain -- --ignored --exact
    /// secret_store::test::a_linux_with_no_secret_service_gives_an_error`
    #[cfg(all(feature = "keychain", linux))]
    #[test]
    #[ignore = "needs a Linux where no Secret Service answers"]
    #[serial]
    fn a_linux_with_no_secret_service_gives_an_error() -> Result<()> {
        use std::sync::atomic::Ordering;

        super::keychain::REAL.store(true, Ordering::SeqCst);
        SessionStore::set_root(temp_dir().join("hilen-secret-test-no-service"));
        SecretStore::set_service("hilen-session-test");
        SecretStore::use_credential_store();
        platform::remove(FILE)?;

        let error = STORE.save("a secret").expect_err("no Secret Service");
        let text = format!("{error:#}");
        assert!(
            text.contains("the secret test-account could not be saved"),
            "{text}"
        );
        assert!(text.contains("no Secret Service"), "{text}");
        assert_eq!(platform::read(FILE)?, None, "no file in place of the store");

        assert!(STORE.load().is_err());
        assert!(STORE.clear().is_err());
        Ok(())
    }

    /// A desktop app that asked the Keychain made a Mac ask for the password
    /// of the login keychain after each new build.
    #[cfg(all(feature = "keychain", macos))]
    #[test]
    #[serial]
    fn a_mac_never_asks_the_credential_store() -> Result<()> {
        use std::sync::atomic::Ordering;

        super::FILES_ONLY.store(super::FILES_BY_DEFAULT, Ordering::SeqCst);
        SessionStore::set_root(temp_dir().join("hilen-secret-test-desktop"));
        SecretStore::set_service("hilen-session-test");

        assert!(!SecretStore::in_credential_store());
        STORE.save("kept in a file")?;
        assert!(platform::read(FILE)?.is_some());
        assert_eq!(STORE.load()?.as_deref(), Some("kept in a file"));
        STORE.clear()
    }
}
