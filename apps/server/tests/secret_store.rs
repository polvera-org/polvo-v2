use polvo::storage::SecretStore;
use tempfile::TempDir;

#[test]
fn secret_store_encrypts_and_decrypts_with_0600_key() {
    let tmp = TempDir::new().unwrap();
    let store = SecretStore::open_or_create(tmp.path()).unwrap();
    let canary = "CANARY_SECRET_99182_XYZ";
    let enc = store.encrypt(canary).unwrap();
    assert!(!enc.contains(canary));
    assert_eq!(store.decrypt(&enc).unwrap(), canary);

    // Reopen from disk
    let store2 = SecretStore::open_or_create(tmp.path()).unwrap();
    assert_eq!(store2.decrypt(&enc).unwrap(), canary);
}
