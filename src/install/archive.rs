//! Unpack release archives. Entries that would land outside the target folder (absolute
//! paths, `..`) are refused, so a hostile archive cannot write elsewhere on disk.

use std::fs::File;
use std::path::{Component, Path, PathBuf};

use crate::platform::ArchiveKind;

/// Unpack `archive` into `dest` (created if needed).
pub fn extract(archive: &Path, kind: ArchiveKind, dest: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dest).map_err(|e| e.to_string())?;
    match kind {
        ArchiveKind::Zip => extract_zip(archive, dest),
        ArchiveKind::TarGz => extract_tar_gz(archive, dest),
        ArchiveKind::Setup => Err("a setup exe is unpacked by ni-payload, not extracted".to_string()),
    }
}

/// `relative` joined onto `dest`, or `None` if it would escape `dest`.
pub fn safe_join(dest: &Path, relative: &Path) -> Option<PathBuf> {
    let mut out = dest.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (out != dest).then_some(out)
}

fn extract_zip(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let Some(relative) = entry.enclosed_name() else {
            let name = entry.name().map(|n| n.into_owned()).unwrap_or_default();
            return Err(format!("unsafe path in archive: {name}"));
        };
        let Some(out) = safe_join(dest, &relative) else {
            continue;
        };
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let mut target = File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut target).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        if let Some(mode) = entry.unix_mode() {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&out, std::fs::Permissions::from_mode(mode));
        }
    }
    Ok(())
}

fn extract_tar_gz(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|e| e.to_string())?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for entry in tar.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let relative = entry.path().map_err(|e| e.to_string())?.into_owned();
        if safe_join(dest, &relative).is_none() {
            return Err(format!("unsafe path in archive: {}", relative.display()));
        }
        // `unpack_in` refuses paths outside `dest` and links that point out of it.
        entry.unpack_in(dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_paths_that_escape() {
        let dest = Path::new("/install");
        assert_eq!(
            safe_join(dest, Path::new("a/b.exe")),
            Some(PathBuf::from("/install/a/b.exe"))
        );
        assert_eq!(safe_join(dest, Path::new("../evil")), None);
        assert_eq!(safe_join(dest, Path::new("/etc/passwd")), None);
        assert_eq!(safe_join(dest, Path::new(".")), None);
    }

    #[test]
    fn unpacks_a_zip() {
        let dir = std::env::temp_dir().join(format!("launcher-zip-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("a.zip");
        {
            let mut writer = zip::ZipWriter::new(File::create(&archive).unwrap());
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("app-1.0/app.exe", options).unwrap();
            std::io::Write::write_all(&mut writer, b"binary").unwrap();
            writer.finish().unwrap();
        }
        let out = dir.join("out");
        extract(&archive, ArchiveKind::Zip, &out).unwrap();
        assert_eq!(
            std::fs::read(out.join("app-1.0").join("app.exe")).unwrap(),
            b"binary"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
