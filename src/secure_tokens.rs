//! API tokens are kept in the OS credential store (keyring). The store is only
//! accessed when there is a token to read or write: on Linux even a probe
//! write makes GNOME Keyring ask the user to unlock it.

use std::collections::HashMap;
use keyring::{Entry, Error};

const SERVICE_NAME: &str = "com.ictglabo.kotomemo";

/// The credential store could not be accessed (missing, locked, cancelled…).
#[derive(Debug)]
struct Unavailable;

trait TokenStore {
    fn get(&self, key: &str) -> Result<Option<String>, Unavailable>;
    fn set(&self, key: &str, value: &str) -> Result<(), Unavailable>;
    fn delete(&self, key: &str) -> Result<(), Unavailable>;
}

struct Keyring;

impl Keyring {
    fn entry(key: &str) -> Result<Entry, Unavailable> {
        Entry::new(SERVICE_NAME, key).map_err(|_| Unavailable)
    }
}

impl TokenStore for Keyring {
    fn get(&self, key: &str) -> Result<Option<String>, Unavailable> {
        match Self::entry(key)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(Error::NoEntry) => Ok(None),
            Err(_) => Err(Unavailable),
        }
    }

    fn set(&self, key: &str, value: &str) -> Result<(), Unavailable> {
        Self::entry(key)?.set_password(value).map_err(|_| Unavailable)
    }

    fn delete(&self, key: &str) -> Result<(), Unavailable> {
        match Self::entry(key)?.delete_credential() {
            Ok(()) | Err(Error::NoEntry) => Ok(()),
            Err(_) => Err(Unavailable),
        }
    }
}

/// Fills in the values that the config file leaves empty from the keyring.
/// Plain-text values from the file are returned as they are.
pub fn sync_tokens_on_load(config_tokens: HashMap<String, String>) -> HashMap<String, String> {
    load_from(&Keyring, config_tokens)
}

/// Stores the tokens in the keyring and returns what to write to the config
/// file. A value that could not be stored stays in the file, so it isn't lost.
pub fn prepare_tokens_for_save(tokens: &HashMap<String, String>) -> HashMap<String, String> {
    save_to(&Keyring, tokens)
}

/// Removes the stored secret of every token whose value the user has emptied.
pub fn delete_cleared_tokens(old: &HashMap<String, String>, new: &HashMap<String, String>) {
    delete_cleared_from(&Keyring, old, new);
}

fn load_from(
    store: &dyn TokenStore,
    mut tokens: HashMap<String, String>,
) -> HashMap<String, String> {
    for (key, value) in tokens.iter_mut().filter(|(_, v)| v.is_empty()) {
        match store.get(key) {
            Ok(Some(stored)) => *value = stored,
            Ok(None) => {}
            // Don't ask the user again for each remaining token.
            Err(Unavailable) => break,
        }
    }
    tokens
}

fn save_to(store: &dyn TokenStore, tokens: &HashMap<String, String>) -> HashMap<String, String> {
    let mut disk_tokens = tokens.clone();
    // An empty value may just mean it could not be loaded, so it never
    // overwrites what the keyring holds.
    for (key, value) in disk_tokens.iter_mut().filter(|(_, v)| !v.is_empty()) {
        if store.set(key, value).is_err() {
            break;
        }
        value.clear();
    }
    disk_tokens
}

fn delete_cleared_from(
    store: &dyn TokenStore,
    old: &HashMap<String, String>,
    new: &HashMap<String, String>,
) {
    for (key, value) in new {
        let was_set = old.get(key).is_some_and(|v| !v.is_empty());
        if value.is_empty() && was_set && store.delete(key).is_err() {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[derive(Default)]
    struct FakeStore {
        secrets: RefCell<HashMap<String, String>>,
        broken: bool,
        calls: Cell<usize>,
    }

    impl FakeStore {
        fn access(&self) -> Result<(), Unavailable> {
            self.calls.set(self.calls.get() + 1);
            if self.broken { Err(Unavailable) } else { Ok(()) }
        }
    }

    impl TokenStore for FakeStore {
        fn get(&self, key: &str) -> Result<Option<String>, Unavailable> {
            self.access()?;
            Ok(self.secrets.borrow().get(key).cloned())
        }
        fn set(&self, key: &str, value: &str) -> Result<(), Unavailable> {
            self.access()?;
            self.secrets.borrow_mut().insert(key.into(), value.into());
            Ok(())
        }
        fn delete(&self, key: &str) -> Result<(), Unavailable> {
            self.access()?;
            self.secrets.borrow_mut().remove(key);
            Ok(())
        }
    }

    fn map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn no_tokens_never_touches_the_store() {
        let store = FakeStore::default();
        load_from(&store, map(&[]));
        save_to(&store, &map(&[]));
        delete_cleared_from(&store, &map(&[]), &map(&[]));
        assert_eq!(store.calls.get(), 0);
    }

    #[test]
    fn save_then_load_round_trips_through_the_store() {
        let store = FakeStore::default();
        let disk = save_to(&store, &map(&[("a", "secret")]));
        assert_eq!(disk, map(&[("a", "")]));
        assert_eq!(load_from(&store, disk), map(&[("a", "secret")]));
    }

    #[test]
    fn unavailable_store_keeps_values_and_asks_once() {
        let store = FakeStore {
            broken: true,
            ..Default::default()
        };
        let tokens = map(&[("a", "1"), ("b", "2")]);
        assert_eq!(save_to(&store, &tokens), tokens);
        assert_eq!(store.calls.get(), 1);

        load_from(&store, map(&[("a", ""), ("b", "")]));
        assert_eq!(store.calls.get(), 2);
    }

    #[test]
    fn empty_value_is_deleted_only_when_the_user_cleared_it() {
        let store = FakeStore::default();
        store.secrets.borrow_mut().insert("a".into(), "secret".into());

        // Not loaded (still empty): saving must leave the secret alone.
        save_to(&store, &map(&[("a", "")]));
        delete_cleared_from(&store, &map(&[("a", "")]), &map(&[("a", "")]));
        assert!(store.secrets.borrow().contains_key("a"));

        delete_cleared_from(&store, &map(&[("a", "secret")]), &map(&[("a", "")]));
        assert!(!store.secrets.borrow().contains_key("a"));
    }
}
