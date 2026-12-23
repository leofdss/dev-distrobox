use std::{fs, io, path::Path};

pub fn with_snapshot_image(file: &Path, name: &str, image: &str) -> io::Result<String> {
    let text = fs::read_to_string(file).map_err(|error| {
        io::Error::new(error.kind(), format!("reading {}: {error}", file.display()))
    })?;
    snapshot_manifest(&text, name, image)
}

fn snapshot_manifest(text: &str, name: &str, image: &str) -> io::Result<String> {
    let mut manifest = String::new();
    let mut found = false;
    for line in text.lines() {
        let content = line
            .split_once(" #")
            .map_or(line, |(value, _)| value)
            .trim();
        // Includes can inherit these settings from another section. Remove the
        // source settings before Assemble resolves the includes.
        if let Some((key, _)) = content.split_once('=')
            && matches!(key.trim(), "image" | "clone" | "pull")
        {
            continue;
        }
        manifest.push_str(line);
        manifest.push('\n');
        if content
            .strip_prefix('[')
            .and_then(|section| section.strip_suffix(']'))
            == Some(name)
        {
            if found {
                return Err(io::Error::other(format!(
                    "duplicate [{name}] section in distrobox.ini"
                )));
            }
            found = true;
            manifest.push_str("image=");
            manifest.push_str(image);
            manifest.push('\n');
        }
    }
    if found {
        Ok(manifest)
    } else {
        Err(io::Error::other(format!(
            "distrobox.ini needs a [{name}] section"
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_inherited_mounts_and_uses_the_snapshot_image() {
        let text = "[base]\nimage=alpine\npull=true\nvolume=/host:/guest\n[box]\ninclude=base\nclone=other\n";
        let expected = "[base]\nvolume=/host:/guest\n[box]\nimage=snapshot\ninclude=base\n";
        assert_eq!(
            snapshot_manifest(text, "box", "snapshot").unwrap(),
            expected
        );
    }

    #[test]
    fn refuses_duplicate_rollback_sections() {
        let text = "[box]\nimage=alpine\n[box]\nhome=/other\n";
        assert!(snapshot_manifest(text, "box", "snapshot").is_err());
    }
}
