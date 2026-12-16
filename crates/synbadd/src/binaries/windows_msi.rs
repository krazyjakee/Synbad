//! Read only the Core files from the checksum-verified v1.17.0 x64 MSI.
//! No installer actions, service registration or administrator access.

use std::io::Cursor;
use std::path::Path;

use anyhow::{ensure, Context, Result};

use super::{CoreLayout, ResolvedCore};

const SERVER: &str = "deskflow-server.exe";
const CLIENT: &str = "deskflow-client.exe";

// Cabinet entries use WiX File IDs, including the VC runtime merge module
// suffix. Keep all output paths fixed and independent of archive contents.
const FILES: &[(&str, &str)] = &[
    ("deskflow_server.exe", SERVER),
    ("deskflow_client.exe", CLIENT),
    ("libcrypto_3_x64.dll", "libcrypto-3-x64.dll"),
    ("libssl_3_x64.dll", "libssl-3-x64.dll"),
    (
        "msvcp140.dll.DFEFC2FE_EEE6_424C_841B_D4E66F0C84A3",
        "msvcp140.dll",
    ),
    (
        "vcruntime140.dll.DFEFC2FE_EEE6_424C_841B_D4E66F0C84A3",
        "vcruntime140.dll",
    ),
    (
        "vcruntime140_1.dll.DFEFC2FE_EEE6_424C_841B_D4E66F0C84A3",
        "vcruntime140_1.dll",
    ),
];

pub(super) fn cached_core(dir: &Path) -> Option<ResolvedCore> {
    FILES
        .iter()
        .all(|(_, name)| {
            dir.join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() > 0)
        })
        .then(|| ResolvedCore {
            layout: CoreLayout::SplitLegacy {
                server: dir.join(SERVER),
                client: dir.join(CLIENT),
            },
        })
}

pub(super) fn extract(bytes: &[u8], dir: &Path) -> Result<()> {
    let mut package = msi::Package::open(Cursor::new(bytes)).context("opening Deskflow MSI")?;
    let stream = package
        .read_stream("cab1.cab")
        .context("reading embedded cab1.cab")?;
    let mut cabinet = cab::Cabinet::new(stream)?;
    for &(id, name) in FILES {
        let mut file = cabinet
            .read_file(id)
            .with_context(|| format!("reading {name} from Deskflow MSI"))?;
        let mut out = std::fs::File::create(dir.join(name))?;
        ensure!(
            std::io::copy(&mut file, &mut out)? > 0,
            "empty {name} in Deskflow MSI"
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binaries::{extract_core_binaries, LayoutKind, WINDOWS_MSI};
    use std::io::Write;

    fn fixture(skip: &str) -> Vec<u8> {
        let mut builder = cab::CabinetBuilder::new();
        let folder = builder.add_folder(cab::CompressionType::MsZip);
        folder.add_file("GuiProgram");
        for &(id, name) in FILES {
            if name != skip {
                folder.add_file(id);
            }
        }
        let mut writer = builder.build(Cursor::new(Vec::new())).unwrap();
        while let Some(mut file) = writer.next_file().unwrap() {
            let name = file.file_name().to_owned();
            file.write_all(name.as_bytes()).unwrap();
        }
        let mut package =
            msi::Package::create(msi::PackageType::Installer, Cursor::new(Vec::new())).unwrap();
        package
            .write_stream("cab1.cab")
            .unwrap()
            .write_all(&writer.finish().unwrap().into_inner())
            .unwrap();
        package.into_inner().unwrap().into_inner()
    }

    #[test]
    fn extracts_only_core_and_requires_all_runtime_libraries() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        extract_core_binaries(&fixture(""), WINDOWS_MSI, dir, LayoutKind::SplitLegacy).unwrap();
        let CoreLayout::SplitLegacy { server, client } = cached_core(dir).unwrap().layout else {
            panic!("expected separate executables");
        };
        assert_eq!(std::fs::read(server).unwrap(), b"deskflow_server.exe");
        assert_eq!(std::fs::read(client).unwrap(), b"deskflow_client.exe");
        assert_eq!(dir.read_dir().unwrap().count(), 7);
        assert!(!dir.join("GuiProgram").exists());
        std::fs::remove_file(dir.join("libssl-3-x64.dll")).unwrap();
        assert!(cached_core(dir).is_none());
    }

    #[test]
    fn rejects_incomplete_installer() {
        let tmp = tempfile::tempdir().unwrap();
        let err = extract(&fixture("msvcp140.dll"), tmp.path()).unwrap_err();
        assert!(err.to_string().contains("msvcp140.dll"));
        assert!(cached_core(tmp.path()).is_none());
    }

    #[test]
    #[ignore = "requires SYNBAD_DESKFLOW_MSI pointing to the upstream v1.17.0 x64 MSI"]
    fn upstream_msi() {
        let bytes = std::fs::read(std::env::var_os("SYNBAD_DESKFLOW_MSI").unwrap()).unwrap();
        crate::binaries::verify_sha(
            &bytes,
            crate::binaries::known_asset_sha(WINDOWS_MSI).unwrap(),
        )
        .unwrap();
        let tmp = tempfile::tempdir().unwrap();
        extract(&bytes, tmp.path()).unwrap();
        assert!(cached_core(tmp.path()).is_some());
        for &(_, name) in FILES {
            assert!(std::fs::read(tmp.path().join(name))
                .unwrap()
                .starts_with(b"MZ"));
        }
    }
}
