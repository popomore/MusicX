//! Known pre-provenance installations can recover their original repository.
use crate::{
    installation::{Snapshot, digest, lacks_record},
    mygo, repository,
};
use anyhow::{Result, ensure};
use musicx_core::{protocol::tr, storage};
use serde_json::json;
use std::{collections::BTreeMap, fs, path::Path};

struct Legacy {
    id: &'static str,
    repository: &'static str,
    commit: &'static str,
    manifest_hash: &'static str,
    entry_hash: &'static str,
}

const KNOWN: &[Legacy] = &[
    Legacy {
        id: "bodian",
        repository: "amqsy/mygo-music-bodian",
        commit: "3e66b9ed9c2a9f75dda565f2866da3e0d910614c",
        manifest_hash: "06de5b8364f7f782c1d684f357e74906c0630c026ded1c6998c60bf13a4991c0",
        entry_hash: "8b2e10df9932e75990c8f1019a62edc65f50be177928948b038dd78fdafc2b47",
    },
    Legacy {
        id: "kugou-lite",
        repository: "bitbyte404/mygo-music-kugou-lite",
        commit: "ec1a51f6f563dcf774c89c0c1633a16f119153f7",
        manifest_hash: "6b715cef6ee8f79366203c131f97c85d45f5cc2d583ca763b4ee3e08b1b6e807",
        entry_hash: "c3175cd7227f68dacd6784d47362489f54192a8f3d587fa79bceb1dd1d6c1d2b",
    },
];

pub(crate) struct Enrollment {
    pub repository: String,
    pub commit: String,
    expected: Snapshot,
    known: bool,
}

pub(crate) fn candidate(dir: &Path, id: &str) -> Result<Option<Enrollment>> {
    if !lacks_record(dir) {
        return Ok(None);
    }
    let manifest = mygo::manifest(dir)?;
    if manifest.id != id || manifest.main != "index.js" {
        return Ok(None);
    }
    if let Some(legacy) = KNOWN.iter().find(|legacy| legacy.id == id) {
        let expected = Snapshot::capture_legacy(dir)?;
        if expected.matches_legacy_files(&BTreeMap::from([
            ("plugin.json".into(), legacy.manifest_hash.into()),
            ("index.js".into(), legacy.entry_hash.into()),
        ])) {
            return Ok(Some(Enrollment {
                repository: legacy.repository.into(),
                commit: legacy.commit.into(),
                expected,
                known: true,
            }));
        }
    }
    if manifest.repository.is_none() || !manifest.metadata.contains_key("sourceCommit") {
        return Ok(None);
    }
    let expected = Snapshot::capture_legacy(dir)?;
    let manifest: mygo::Manifest = serde_json::from_slice(&expected.manifest)?;
    let commit = manifest
        .metadata
        .get("sourceCommit")
        .and_then(|value| value.as_str());
    let Some((repository, commit)) = manifest.repository.as_deref().zip(commit.filter(|commit| {
        commit.len() == 40 && commit.bytes().all(|byte| byte.is_ascii_hexdigit())
    })) else {
        return Ok(None);
    };
    if manifest.id != id || manifest.main != "index.js" {
        return Ok(None);
    }
    Ok(Some(Enrollment {
        repository: repository::parse_repository(repository)?,
        commit: commit.into(),
        expected,
        known: false,
    }))
}

fn normalized(mut manifest: mygo::Manifest) -> Result<serde_json::Value> {
    manifest.main = "index.js".into();
    manifest.repository = None;
    manifest.metadata.remove("sourceCommit");
    manifest.metadata.remove("sourceVersion");
    Ok(serde_json::to_value(manifest)?)
}

impl Enrollment {
    pub fn enroll(&self, dir: &Path, api: &str) -> Result<()> {
        let mut manifest: mygo::Manifest = serde_json::from_slice(&self.expected.manifest)?;
        let (entry, locales) = if self.known {
            (self.expected.legacy_entry(dir)?, BTreeMap::new())
        } else {
            let package = repository::pinned_from(&self.repository, &self.commit, api)?;
            let upstream: mygo::Manifest = serde_json::from_slice(&package.manifest)?;
            let entry =
                crate::script::javascript(&upstream.main, std::str::from_utf8(&package.script)?)?;
            let mut files = BTreeMap::from([
                ("plugin.json".into(), digest(&self.expected.manifest)),
                ("index.js".into(), digest(entry.as_bytes())),
            ]);
            for (language, bytes) in &package.locales {
                files.insert(format!("locales/{language}.json"), digest(bytes));
            }
            ensure!(
                self.expected.matches_legacy_files(&files)
                    && normalized(upstream)?
                        == normalized(serde_json::from_slice(&self.expected.manifest)?)?,
                tr!("Legacy plugin files do not match their repository")
            );
            (entry.into_bytes(), package.locales)
        };
        manifest.repository = Some(format!("https://github.com/{}", self.repository));
        manifest.metadata.remove("sourceVersion");
        manifest
            .metadata
            .insert("sourceCommit".into(), json!(self.commit));
        let staging = mygo::plugin_root()?.join(format!(".legacy-{}", storage::random_hex::<8>()));
        fs::create_dir(&staging)?;
        let result = (|| -> Result<()> {
            fs::write(staging.join("plugin.json"), serde_json::to_vec(&manifest)?)?;
            fs::write(staging.join("index.js"), entry)?;
            if !locales.is_empty() {
                fs::create_dir(staging.join("locales"))?;
                for (language, contents) in locales {
                    fs::write(
                        staging.join("locales").join(format!("{language}.json")),
                        contents,
                    )?;
                }
            }
            mygo::install_repository(&staging, true, Some(&self.expected))?;
            Ok(())
        })();
        let _ = fs::remove_dir_all(staging);
        result
    }
}
