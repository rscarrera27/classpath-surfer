//! JAR-level manifest diff for safe incremental indexing.

use std::collections::{BTreeMap, BTreeSet};

use super::{ArtifactInfo, ClasspathManifest};

/// Artifact changes between two manifests, keyed by JAR path.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ManifestDiff {
    /// JARs present only in the current manifest.
    pub added: BTreeSet<String>,
    /// JARs present only in the previous manifest.
    pub removed: BTreeSet<String>,
    /// JARs retained at the same path whose coordinates, sources, or local file changed.
    pub changed: BTreeSet<String>,
    /// JARs whose indexed content and metadata are unchanged.
    pub unchanged: BTreeSet<String>,
}

/// Compute the artifact diff. Classpath-only changes intentionally produce no
/// document changes because classpath membership lives solely in the manifest.
pub fn compute_diff(current: &ClasspathManifest, previous: &ClasspathManifest) -> ManifestDiff {
    let current = artifact_map(current);
    let previous = artifact_map(previous);
    let current_keys: BTreeSet<_> = current.keys().cloned().collect();
    let previous_keys: BTreeSet<_> = previous.keys().cloned().collect();

    let (changed, unchanged) = current_keys
        .intersection(&previous_keys)
        .cloned()
        .partition(|jar| current[jar] != previous[jar]);

    ManifestDiff {
        added: current_keys.difference(&previous_keys).cloned().collect(),
        removed: previous_keys.difference(&current_keys).cloned().collect(),
        changed,
        unchanged,
    }
}

fn artifact_map(manifest: &ClasspathManifest) -> BTreeMap<String, &ArtifactInfo> {
    manifest
        .artifacts
        .iter()
        .map(|artifact| (artifact.jar_key(), artifact))
        .collect()
}
