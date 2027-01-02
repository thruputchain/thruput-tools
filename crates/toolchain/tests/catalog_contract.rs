use thruput_toolchain::{Catalog, CatalogError, HostTarget};

const PUBLIC_BASE_URL: &str =
    "https://groundhog-public-release-artifacts-017820684264.s3.us-west-2.amazonaws.com";

#[test]
fn embedded_catalog_pins_the_published_default_matrix() {
    let catalog = Catalog::embedded().expect("bug: embedded catalog should validate");

    let version = "0.1.38-rc.8";
    assert_eq!(catalog.default_version(), version);
    assert_eq!(
        catalog.resolve_version(None).expect("bug: default exists"),
        version
    );

    let expected = [
        (
            HostTarget::LinuxX86_64,
            "420ed8f2de142e5b9d65886dcacee1ff4d32d7903d3387d0694e0709658d37d2",
            12_913_225,
        ),
        (
            HostTarget::LinuxAarch64,
            "4bd8dc9ebdda45986ad263b65c1c54f845da50a8be2f9aaa9cf32a8d8235a708",
            12_388_171,
        ),
        (
            HostTarget::MacosAarch64,
            "e334b3a0c2930119df6d7a802fa30809dbff1f7707dd2bbf5e74953aa740984c",
            10_150_113,
        ),
    ];

    for (target, sha256, size) in expected {
        let artifact = catalog
            .artifact(version, target)
            .expect("bug: default target should exist");
        assert_eq!(artifact.sha256(), sha256);
        assert_eq!(artifact.size(), size);
        assert!(artifact.has_required_bundle_files());
        assert!(
            artifact
                .files()
                .iter()
                .all(|file| file.path() != "contracts/dev_wallet.rv32a")
        );
    }
}

#[test]
fn embedded_catalog_keeps_earlier_releases_selectable() {
    let catalog = Catalog::embedded().expect("bug: embedded catalog should validate");

    // Users may have saved an earlier default as their selected version.
    for version in [
        "0.1.29-rc.5",
        "0.1.30-rc.1",
        "0.1.30-rc.2",
        "0.1.30-rc.3",
        "0.1.30-rc.5",
        "0.1.30-rc.6",
        "0.1.31-rc.1",
        "0.1.31-rc.2",
        "0.1.31-rc.3",
        "0.1.31-rc.4",
        "0.1.31-rc.7",
        "0.1.31-rc.8",
        "0.1.31-rc.9",
        "0.1.31-rc.10",
        "0.1.31-rc.11",
        "0.1.31-rc.12",
        "0.1.31-rc.14",
        "0.1.31-rc.16",
        "0.1.31",
        "0.1.32",
        "0.1.33",
        "0.1.34",
        "0.1.35",
        "0.1.36",
        "0.1.37",
        "0.1.38-rc.1",
        "0.1.38-rc.2",
        "0.1.38-rc.3",
        "0.1.38-rc.4",
        "0.1.38-rc.5",
        "0.1.38-rc.6",
        "0.1.38-rc.7",
    ] {
        assert_eq!(
            catalog
                .resolve_version(Some(version))
                .expect("bug: earlier release should remain selectable"),
            version
        );
        for target in [
            HostTarget::LinuxX86_64,
            HostTarget::LinuxAarch64,
            HostTarget::MacosAarch64,
        ] {
            assert!(
                catalog
                    .artifact(version, target)
                    .expect("bug: earlier release target should exist")
                    .has_required_bundle_files()
            );
        }
    }
}

#[test]
fn target_detection_accepts_only_the_managed_v1_matrix() {
    assert_eq!(
        HostTarget::from_os_arch("linux", "x86_64").expect("bug: supported target"),
        HostTarget::LinuxX86_64
    );
    assert_eq!(
        HostTarget::from_os_arch("linux", "aarch64").expect("bug: supported target"),
        HostTarget::LinuxAarch64
    );
    assert_eq!(
        HostTarget::from_os_arch("macos", "aarch64").expect("bug: supported target"),
        HostTarget::MacosAarch64
    );
    assert!(matches!(
        HostTarget::from_os_arch("macos", "x86_64"),
        Err(CatalogError::UnsupportedHost { .. })
    ));
}

#[test]
fn catalog_rejects_unknown_versions_and_targets() {
    let catalog = Catalog::embedded().expect("bug: embedded catalog should validate");

    assert!(matches!(
        catalog.resolve_version(Some("0.1.12")),
        Err(CatalogError::UnknownVersion { .. })
    ));
    assert!(matches!(
        catalog.artifact_for_triple("0.1.30-rc.5", "x86_64-apple-darwin"),
        Err(CatalogError::UnsupportedTarget { .. })
    ));
}

#[test]
fn public_url_uses_the_catalog_object_key() {
    let catalog = Catalog::embedded().expect("bug: embedded catalog should validate");
    let artifact = catalog
        .artifact("0.1.30-rc.5", HostTarget::LinuxX86_64)
        .expect("bug: default target should exist");

    assert_eq!(
        artifact
            .public_url(PUBLIC_BASE_URL)
            .expect("bug: base URL should be valid")
            .as_str(),
        "https://groundhog-public-release-artifacts-017820684264.s3.us-west-2.amazonaws.com/hog-devnode/0.1.30-rc.5/hog-devnode_0.1.30-rc.5_x86_64-unknown-linux-gnu.tar.gz"
    );
}

#[test]
fn catalog_validation_rejects_a_checksum_change() {
    let mut value: serde_json::Value = serde_json::from_slice(Catalog::embedded_bytes())
        .expect("bug: embedded catalog should be JSON");
    value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["sha256"] =
        serde_json::Value::String("not-a-sha256".to_string());
    let bytes = serde_json::to_vec(&value).expect("bug: test JSON should serialize");

    assert!(matches!(
        Catalog::parse(&bytes),
        Err(CatalogError::InvalidSha256 { .. })
    ));
}

#[test]
fn catalog_validation_rejects_an_object_key_change() {
    let mut value: serde_json::Value = serde_json::from_slice(Catalog::embedded_bytes())
        .expect("bug: embedded catalog should be JSON");
    value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["objectKey"] =
        serde_json::Value::String("somewhere-else/archive.tar.gz".to_string());
    let bytes = serde_json::to_vec(&value).expect("bug: test JSON should serialize");

    assert!(matches!(
        Catalog::parse(&bytes),
        Err(CatalogError::ObjectKeyMismatch { .. })
    ));
}

#[test]
fn catalog_validation_rejects_a_missing_required_file() {
    let mut value: serde_json::Value = serde_json::from_slice(Catalog::embedded_bytes())
        .expect("bug: embedded catalog should be JSON");
    value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["files"] =
        serde_json::json!([{"kind": "executable", "path": "hog-devnode"}]);
    let bytes = serde_json::to_vec(&value).expect("bug: test JSON should serialize");

    assert!(matches!(
        Catalog::parse(&bytes),
        Err(CatalogError::InvalidFileSet { .. })
    ));
}

#[test]
fn catalog_validation_rejects_non_normalized_paths() {
    let mut value: serde_json::Value = serde_json::from_slice(Catalog::embedded_bytes())
        .expect("bug: embedded catalog should be JSON");
    value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["files"][0]["path"] =
        serde_json::Value::String("contracts//dev_wallet.rv32a".to_string());
    let bytes = serde_json::to_vec(&value).expect("bug: test JSON should serialize");

    assert!(matches!(
        Catalog::parse(&bytes),
        Err(CatalogError::InvalidFileSet { .. })
    ));
}

#[test]
fn public_url_rejects_stateful_or_non_http_sources() {
    let catalog = Catalog::embedded().expect("bug: embedded catalog should validate");
    let artifact = catalog
        .artifact("0.1.30-rc.5", HostTarget::LinuxX86_64)
        .expect("bug: default target should exist");

    assert!(matches!(
        artifact.public_url("file:///tmp/artifacts"),
        Err(CatalogError::UnsupportedBaseUrlScheme)
    ));
    assert!(matches!(
        artifact.public_url("https://example.test/artifacts?version=wrong"),
        Err(CatalogError::StatefulBaseUrl)
    ));
    assert!(matches!(
        artifact.public_url("https://user:secret@example.test"),
        Err(CatalogError::StatefulBaseUrl)
    ));
}

#[test]
fn catalog_rejects_malformed_runtime_minimums() {
    for minimum in ["", ".", "26.", "2..38", "2.x", "18446744073709551616"] {
        let mut value: serde_json::Value =
            serde_json::from_slice(Catalog::embedded_bytes()).unwrap();
        value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["compatibility"]
            ["minimumVersion"] = minimum.into();
        assert!(matches!(
            Catalog::parse(&serde_json::to_vec(&value).unwrap()),
            Err(CatalogError::InvalidCompatibility { .. })
        ));
    }
}

#[test]
fn artifact_enforces_its_catalog_runtime_minimum_on_the_current_host() {
    let target = HostTarget::current().unwrap();
    let mut value: serde_json::Value = serde_json::from_slice(Catalog::embedded_bytes()).unwrap();
    let version = value["defaultVersion"].as_str().unwrap().to_owned();
    value["versions"][&version]["targets"][target.triple()]["compatibility"]["minimumVersion"] =
        "999999.0".into();
    let catalog = Catalog::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(matches!(
        catalog
            .artifact(catalog.default_version(), target)
            .unwrap()
            .validate_current_host(target),
        Err(CatalogError::IncompatibleRuntime { .. })
    ));
}

#[test]
fn native_bundle_requires_genesis_but_no_dev_wallet() {
    let mut value: serde_json::Value = serde_json::from_slice(Catalog::embedded_bytes()).unwrap();
    let files = value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["files"]
        .as_array_mut()
        .unwrap();
    files.retain(|file| file["path"] != "contracts/dev_wallet.rv32a");
    let catalog = Catalog::parse(&serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(
        catalog
            .artifact("0.1.30-rc.5", HostTarget::LinuxX86_64)
            .unwrap()
            .has_required_bundle_files()
    );
    let files = value["versions"]["0.1.30-rc.5"]["targets"]["x86_64-unknown-linux-gnu"]["files"]
        .as_array_mut()
        .unwrap();
    files.retain(|file| file["path"] != "contracts/genesis_root.rv32a");
    assert!(matches!(
        Catalog::parse(&serde_json::to_vec(&value).unwrap()),
        Err(CatalogError::InvalidFileSet { .. })
    ));
}
