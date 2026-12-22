//! IV stores both slots on the cartridge.
pub mod browser;
use crate::Result;
pub use dagda_host::saves::{backup, Prepared, Session};
use dagda_host::saves::{check, list, restore};
use std::{fs::File, path::Path};

pub enum Operation {
    Backup,
    List,
    Restore(String),
}

fn slot(root: &Path, number: u8) -> Result<String> {
    use std::io::Read;
    let file = root.join(format!(
        "savedata/{:016X}/sdds4game{number}.sav",
        crate::iv::TITLE
    ));
    if !file.try_exists()? {
        return Ok("empty".into());
    }
    let mut file = File::open(file)?;
    let mut bytes = [0u8; 0x100];
    if file.metadata()?.len() != 0x24e30
        || file.read_exact(&mut bytes).is_err()
        || !bytes.starts_with(b"DDS4GAME")
        || bytes[12..16] != 0x24db0u32.to_le_bytes()
    {
        return Ok("invalid header".into());
    }
    let raw = &bytes[0x80..0x92];
    let name = crate::game::decode(raw.split(|&c| c == 0).next().unwrap_or_default());
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let level = bytes[0xcc];
    let badge = crate::pages::FileProgress {
        endings: bytes[0xcd],
        cycles: u16::from_le_bytes([bytes[0xe6], bytes[0xe7]]),
    }
    .label();
    let seconds = u32::from_le_bytes(bytes[0xd0..0xd4].try_into().unwrap());
    let mut line = format!(
        "{name} Lv.{level} {}:{:02}:{:02}",
        seconds / 3600,
        seconds / 60 % 60,
        seconds % 60
    );
    if !badge.is_empty() {
        line.push(' ');
        line.push_str(&badge);
    }
    Ok(line)
}

pub fn manage(data: &Path, op: Operation) -> Result<()> {
    let _session = Session::acquire(data)?;
    match op {
        Operation::Backup => println!("{}", backup(data)?.ok_or("No saves available")?),
        Operation::Restore(id) => restore(data, &id)?,
        Operation::List => {
            for id in list(data)?.into_iter().rev() {
                if check(data, &id).is_err() {
                    println!("{id}\tunverified");
                    continue;
                }
                let root = data.join("backups").join(&id);
                println!("{id}\t1  {}\t2  {}", slot(&root, 1)?, slot(&root, 2)?);
            }
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    #[test]
    fn two_cartridge_slots_distinguish_empty_and_truncated_data() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        let folder = root.join("savedata/00040000000E5C00");
        fs::create_dir_all(&folder)?;
        let mut bytes = vec![0u8; 0x24e30];
        bytes[..8].copy_from_slice(b"DDS4GAME");
        bytes[12..16].copy_from_slice(&0x24db0u32.to_le_bytes());
        bytes[0x80..0x84].copy_from_slice(b"Test");
        bytes[0xcc] = 3;
        bytes[0xd0..0xd4].copy_from_slice(&2583u32.to_le_bytes());
        fs::write(folder.join("sdds4game2.sav"), &bytes)?;
        assert_eq!(slot(root, 2)?, "Test Lv.3 0:43:03");
        bytes[0xcd] = 4;
        fs::write(folder.join("sdds4game2.sav"), &bytes)?;
        assert_eq!(slot(root, 2)?, "Test Lv.3 0:43:03 Clear Data");
        bytes[0xe6] = 1;
        fs::write(folder.join("sdds4game2.sav"), &bytes)?;
        assert_eq!(slot(root, 2)?, "Test Lv.3 0:43:03 Cycle 2");
        assert_eq!(slot(root, 1)?, "empty");
        fs::write(folder.join("sdds4game1.sav"), &bytes[..0x100])?;
        assert_eq!(slot(root, 1)?, "invalid header");
        Ok(())
    }
}
