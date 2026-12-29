//! Fight a chosen Fiend instead of a regular encounter in a disposable
//! copy of the user's profile. Story battle records are separate.
use crate::{Options, Result};
use sha2::{Digest, Sha256};
use std::{fs, path::Path};
const TABLE: &str = "battle/EncountData.tbb";

pub fn select(name: &str) -> Result<u16> {
    match name {
        "trumpeter"=>Ok(982),"pale-rider"=>Ok(983),"black-rider"=>Ok(984),"red-rider"=>Ok(985),
        "white-rider"=>Ok(986),"chemtrail"=>Ok(987),"matador"=>Ok(988),
        _=>Err("Choose trumpeter, pale-rider, black-rider, red-rider, white-rider, chemtrail or matador".into())
    }
}
fn encounters(table: &mut [u8], id: u16) -> Result<()> {
    if !(982..=988).contains(&id)
        || format!("{:x}", Sha256::digest(&*table))
            != "c1708e5a31cce88cc83b5e3f56e7fa51c8e42021085fe975680f8b7d37e0831f"
    {
        return Err("Unrecognized USA encounter table or Fiend".into());
    }
    // Verified third table, 1501 records of 28 bytes. Preserve group
    // weights and unused rows, replace opponents and clear reinforcements.
    for row in table[67408..67408 + 1501 * 28].chunks_exact_mut(28) {
        if row[12..24].iter().any(|&x| x != 0) {
            row[12..14].copy_from_slice(&id.to_le_bytes());
            row[14..].fill(0);
        }
    }
    Ok(())
}
pub fn play(mut o: Options, id: u16) -> Result<()> {
    if o.safe_mode
        || o.console
        || o.profile.is_some()
        || o.manage_mods
        || o.addons.update.is_some()
        || o.record.is_some()
    {
        return Err(
            "Use a standalone USA base game without an update or custom profile for practice."
                .into(),
        );
    }
    let title = zakuro_fs::Title::load(&o.game)?;
    let mut bytes = mido::mods::original(&title, TABLE)?.to_vec();
    encounters(&mut bytes, id)?;
    drop(title);
    let source = o.data.clone();
    let tmp = tempfile::Builder::new()
        .prefix("masakado-practice-")
        .tempdir()?;
    o.data = tmp.path().to_owned();
    copy_user(&source, &o.data)?;
    o.prefs.mods = Default::default();
    o.prefs.text_locale = "en";
    o.prefs.movie_policy = "auto";
    let file = zakuro_core::mods::dir(&o.data, crate::iv::TITLE)
        .join("romfs")
        .join(TABLE);
    fs::create_dir_all(file.parent().unwrap())?;
    fs::write(file, bytes)?;
    println!(
        "Fiend practice {id}. All regular encounters are replaced. Saves are discarded on exit."
    );
    // Never start the achievements channel, apply a restore to the real
    // profile or follow a restart into a non-practice session.
    crate::play(&o, &mut None)?;
    if o.trace || !o.dump.is_empty() {
        let out = tempfile::Builder::new()
            .prefix("practice-")
            .tempdir_in(&source)?;
        if o.trace {
            fs::copy(o.data.join("trace.tsv"), out.path().join("trace.tsv"))?;
        }
        for frame in &o.dump {
            let name = format!("screen-{frame}.ppm");
            let src = o.data.join("captures").join(&name);
            if src.is_file() {
                fs::copy(src, out.path().join(name))?;
            }
        }
        println!("practice_output={}", out.keep().display());
    }
    Ok(())
}
fn copy_user(from: &Path, to: &Path) -> Result<()> {
    let user = from.join("user");
    if user.try_exists()? {
        let target = to.join("user");
        if mido::saves::hash(&user, Some(&target))? != mido::saves::hash(&target, None)? {
            return Err("Practice save copy failed verification".into());
        }
    }
    Ok(())
}
#[test]
fn practice_isolated_from_both_save_trees() -> Result<()> {
    let src = tempfile::tempdir()?;
    let dst = tempfile::tempdir()?;
    for name in ["savedata", "extdata"] {
        let path = src.path().join("user").join(name);
        fs::create_dir_all(&path)?;
        fs::write(path.join("save"), b"original")?;
    }
    copy_user(src.path(), dst.path())?;
    for name in ["savedata", "extdata"] {
        let path = Path::new("user").join(name).join("save");
        fs::write(dst.path().join(&path), b"trial")?;
        assert_eq!(fs::read(src.path().join(path))?, b"original");
    }
    assert!(select("unknown").is_err());
    assert!(encounters(&mut [], select("matador")?).is_err());
    Ok(())
}

/// Same two spawn bytes as Fiend Fixer 1.0.1 (gamebanana.com/tools/23039).
/// The active record starts after the 0x80-byte slot header. Do this once
/// on request so the game can consume/reset the flags normally.
pub fn enable_spawns(memory: &mut zakuro_core::memory::Memory) -> bool {
    let Some(base) = crate::game::ptr(memory, 0x43e2ac) else {
        return false;
    };
    let field = base + (0xbad2 - 0x80);
    if crate::pages::half(memory, field).is_none() {
        return false;
    }
    memory.write_bytes(field, &[255, 255]);
    crate::pages::half(memory, field) == Some(0xffff)
}
