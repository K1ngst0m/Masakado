//! One local state per locked profile. Save files remain authoritative.
//! Never import a state from a mod, replay or a different installation.
use crate::{Options, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zakuro_core::System;
const MAGIC: &[u8; 8] = b"IVSLOT02";
const MAX: u64 = 512 << 20;

fn file_key(hash: &mut Sha256, path: &Path) -> Result<()> {
    let meta = fs::metadata(path)?;
    hash.update(path.canonicalize()?.as_os_str().as_encoded_bytes());
    hash.update(meta.len().to_le_bytes());
    hash.update(
        meta.modified()?
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
            .to_le_bytes(),
    );
    Ok(())
}
fn identity(o: &Options) -> Result<[u8; 32]> {
    let mut h = Sha256::new();
    h.update(MAGIC);
    let mut exe = fs::File::open(std::env::current_exe()?)?;
    std::io::copy(&mut exe, &mut h)?;
    h.update(o.data.canonicalize()?.as_os_str().as_encoded_bytes());
    for file in [
        Some(&o.game),
        o.addons.update.as_ref(),
        o.addons.dlc.as_ref(),
        o.profile.as_ref(),
    ]
    .into_iter()
    .flatten()
    {
        file_key(&mut h, file)?;
    }
    for f in [
        "loaded-mods.json",
        "mods/installed.toml",
        "profile.toml",
        "texture-packs/library.json",
    ] {
        let p = o.data.join(f);
        if p.try_exists()? {
            h.update(f);
            h.update(Sha256::digest(fs::read(p)?));
        }
    }
    h.update(format!(
        "{:?}/{}/{}/{}/{}/{}/{}/{}/{}",
        o.prefs.mods,
        o.prefs.movie_policy,
        o.prefs.text_locale,
        o.resolution,
        o.aspect,
        o.interpolate,
        o.safe_mode,
        o.prefs.neutral_limit,
        o.prefs.visual_fix
    ));
    Ok(h.finalize().into())
}
fn path(o: &Options) -> PathBuf {
    o.data.join("quick").join("field.state")
}
fn disk(data: &Path) -> Result<[u8; 32]> {
    let (tree, _) = mido::saves::hash(&data.join("user"), None)?;
    Ok(Sha256::digest(tree).into())
}
fn checksum(build: &[u8; 32], tree: &[u8; 32], snapshot: &[u8]) -> [u8; 32] {
    Sha256::new()
        .chain_update(build)
        .chain_update(tree)
        .chain_update(snapshot)
        .finalize()
        .into()
}
fn publish(o: &Options, tree: [u8; 32], snapshot: &[u8]) -> Result<()> {
    if snapshot.is_empty() || snapshot.len() as u64 > MAX {
        return Err("State size out of range".into());
    }
    let key = identity(o)?;
    let file = path(o);
    let parent = file.parent().unwrap();
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(MAGIC)?;
    tmp.write_all(&key)?;
    tmp.write_all(&tree)?;
    tmp.write_all(&checksum(&key, &tree, snapshot))?;
    tmp.write_all(snapshot)?;
    tmp.as_file().sync_all()?;
    if disk(&o.data)? != tree {
        return Err("Save data changed during capture".into());
    }
    tmp.persist(file)?;
    Ok(())
}
pub fn capture(s: &mut System, o: &Options) -> Result<()> {
    let tree = disk(&o.data)?;
    publish(o, tree, &s.save_state()?)
}
pub fn read(o: &Options) -> Result<Vec<u8>> {
    let file = path(o);
    if !file.try_exists()? {
        return Err("No field state saved".into());
    }
    let meta = file.symlink_metadata()?;
    if !meta.is_file() || !(105..=MAX + 104).contains(&meta.len()) {
        return Err("Invalid field state".into());
    }
    let mut f = fs::File::open(file)?;
    let mut header = [0; 104];
    f.read_exact(&mut header)?;
    let key = identity(o)?;
    if &header[..8] != MAGIC || header[8..40] != key {
        return Err("Different game, build or settings".into());
    }
    let tree = disk(&o.data)?;
    if header[40..72] != tree {
        return Err("Save data changed. Load cancelled.".into());
    }
    let mut bytes = Vec::new();
    f.take(MAX + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 + 104 != meta.len() || header[72..] != checksum(&key, &tree, &bytes) {
        return Err("Invalid field state".into());
    }
    Ok(bytes)
}

#[test]
fn persistent_slot_checks_disk_build_and_integrity_before_restore() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut o = Options {
        game: root.join("game"),
        data: root.to_owned(),
        ..Default::default()
    };
    fs::write(&o.game, b"game")?;
    let user = root.join("user");
    fs::create_dir_all(user.join("savedata"))?;
    let file = user.join("savedata/slot");
    fs::write(&file, b"old")?;
    let tree = disk(root)?;
    assert!(read(&o).is_err());
    publish(&o, tree, b"snapshot")?;
    assert_eq!(read(&o)?, b"snapshot");
    fs::write(&file, b"other")?;
    assert!(read(&o).is_err() && publish(&o, tree, b"new").is_err());
    fs::write(&file, b"old")?;
    assert_eq!(read(&o)?, b"snapshot");
    fs::create_dir_all(user.join("extdata"))?;
    fs::write(user.join("extdata/new"), b"x")?;
    assert!(read(&o).is_err());
    publish(&o, disk(root)?, b"next")?;
    o.prefs.neutral_limit = 12;
    assert!(read(&o).is_err());
    o.prefs.neutral_limit = 8;
    let mut bytes = fs::read(path(&o))?;
    bytes[104] ^= 1;
    fs::write(path(&o), bytes)?;
    assert!(read(&o).is_err());
    Ok(())
}
