pub mod communication;
pub mod google_extras;
pub mod infra;
pub mod korea;
pub mod media_finance;
pub mod microsoft;
pub mod productivity;

use crate::rest::RestConnectorSpec;

pub fn find_rest_connector(kind: &str) -> Option<RestConnectorSpec> {
    infra::find(kind)
        .or_else(|| microsoft::find(kind))
        .or_else(|| google_extras::find(kind))
        .or_else(|| communication::find(kind))
        .or_else(|| productivity::find(kind))
        .or_else(|| media_finance::find(kind))
        .or_else(|| korea::find(kind))
}

pub fn all_rest_connector_kinds() -> Vec<&'static str> {
    let mut kinds = Vec::new();
    kinds.extend_from_slice(infra::KINDS);
    kinds.extend_from_slice(microsoft::KINDS);
    kinds.extend_from_slice(google_extras::KINDS);
    kinds.extend_from_slice(communication::KINDS);
    kinds.extend_from_slice(productivity::KINDS);
    kinds.extend_from_slice(media_finance::KINDS);
    kinds.extend_from_slice(korea::KINDS);
    kinds
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn all_rest_connectors_resolve_with_unique_tool_names() {
        let kinds = all_rest_connector_kinds();
        assert!(kinds.len() >= 55);
        let mut seen_kinds = HashSet::new();
        for kind in kinds {
            assert!(seen_kinds.insert(kind), "duplicate builtin kind: {kind}");
            let spec = find_rest_connector(kind).expect("connector should exist");
            assert_eq!(spec.kind, kind);
            assert!(!spec.tools.is_empty(), "connector {kind} has no tools");
            let mut tool_names = HashSet::new();
            for tool in &spec.tools {
                assert!(
                    tool_names.insert(tool.name),
                    "duplicate tool {} in {kind}",
                    tool.name
                );
                assert_ne!(tool.description.trim(), "");
            }
        }
    }
}
