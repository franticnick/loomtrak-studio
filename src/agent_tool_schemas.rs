//! MCP/AI tool catalog: schema helpers, read-only/stateless classification,
//! and the complete tool definition list assembled from domain schema modules.

use crate::json::Json;

/// Tool catalog size exposed by `tools/list` / AI Assist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ToolProfile {
    /// Complete tool catalog (best for large-context cloud models).
    #[default]
    Full,
    /// Compact ~28-tool catalog + `search_tools` (4× smaller context for
    /// 7B-14B local models; `call_tool` still accepts every tool name).
    Core,
}

impl ToolProfile {
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "full" | "all" => Some(Self::Full),
            "core" | "compact" | "small" => Some(Self::Core),
            _ => None,
        }
    }
}

pub(crate) fn tool_def(
    name: &str,
    description: &str,
    props: Vec<(&str, Json)>,
    required: Vec<&str>,
) -> Json {
    let mut schema = vec![
        ("type", Json::str("object")),
        ("properties", Json::obj(props)),
    ];
    if !required.is_empty() {
        schema.push((
            "required",
            Json::Array(required.into_iter().map(Json::str).collect()),
        ));
    }
    let read_only = is_read_only_tool(name);
    let destructive = matches!(
        name,
        "new_song"
            | "create_starter"
            | "load_song"
            | "remove_instruments"
            | "remove_layer"
            | "delete_matrix_slot"
    );
    let annotations = Json::obj(vec![
        ("readOnlyHint", Json::Bool(read_only)),
        ("destructiveHint", Json::Bool(destructive)),
    ]);
    Json::obj(vec![
        ("name", Json::str(name)),
        ("description", Json::str(description)),
        ("inputSchema", Json::obj(schema)),
        ("annotations", annotations),
    ])
}

pub(crate) fn prop(ty: &str, desc: &str) -> Json {
    Json::obj(vec![
        ("type", Json::str(ty)),
        ("description", Json::str(desc)),
    ])
}

pub(crate) fn prop_enum(desc: &str, values: &[&str]) -> Json {
    Json::obj(vec![
        ("type", Json::str("string")),
        ("description", Json::str(desc)),
        (
            "enum",
            Json::Array(values.iter().map(|v| Json::str(*v)).collect()),
        ),
    ])
}

pub(crate) fn prop_int_range(desc: &str, min: i64, max: i64) -> Json {
    Json::obj(vec![
        ("type", Json::str("integer")),
        ("description", Json::str(desc)),
        ("minimum", Json::int(min)),
        ("maximum", Json::int(max)),
    ])
}

pub(crate) fn prop_num_range(desc: &str, min: f64, max: f64) -> Json {
    Json::obj(vec![
        ("type", Json::str("number")),
        ("description", Json::str(desc)),
        ("minimum", Json::Number(min)),
        ("maximum", Json::Number(max)),
    ])
}

pub(crate) fn prop_array(desc: &str, items: Json) -> Json {
    Json::obj(vec![
        ("type", Json::str("array")),
        ("description", Json::str(desc)),
        ("items", items),
    ])
}

pub(crate) fn prop_object(desc: &str, props: Vec<(&str, Json)>, required: Vec<&str>) -> Json {
    let mut obj = vec![
        ("type", Json::str("object")),
        ("description", Json::str(desc)),
        ("properties", Json::obj(props)),
    ];
    if !required.is_empty() {
        obj.push((
            "required",
            Json::Array(required.into_iter().map(Json::str).collect()),
        ));
    }
    Json::obj(obj)
}

/// Curated high-leverage tools included in [`ToolProfile::Core`].
pub fn is_core_tool(name: &str) -> bool {
    matches!(
        name,
        "search_tools"
            | "get_song_summary"
            | "list_instruments"
            | "get_pattern"
            | "list_scales"
            | "get_mixer_state"
            | "analyze_mix"
            | "analyze_masking"
            | "analyze_timbre"
            | "analyze_composition"
            | "new_song"
            | "create_starter"
            | "set_song_meta"
            | "write_track"
            | "write_progression"
            | "generate_drums"
            | "generate_bassline"
            | "generate_melody"
            | "transform_pattern"
            | "create_sid_kit"
            | "create_loom3_acid"
            | "set_mixer"
            | "apply_song_patch"
            | "export_preview"
            | "apply_transition"
            | "replace_instrument"
            | "undo"
            | "redo"
    )
}

/// Read-only inspection/analysis tools that never modify the module or push
/// undo snapshots. Shared by AI Assist and the live MCP bridge.
pub fn is_read_only_tool(name: &str) -> bool {
    matches!(
        name,
        "search_tools"
            | "get_song_summary"
            | "list_scales"
            | "get_scale"
            | "describe_scale"
            | "list_instruments"
            | "get_instrument"
            | "list_presets"
            | "list_effects"
            | "list_audio_files"
            | "get_pattern"
            | "get_grid"
            | "get_matrix_orders"
            | "get_master_fx"
            | "analyze_audio"
            | "analyze_mix"
            | "analyze_spectrum"
            | "analyze_masking"
            | "analyze_clipping"
            | "compare_stems"
            | "analyze_arrangement"
            | "analyze_composition"
            | "critique_song"
            | "critique_melody"
            | "analyze_timbre"
            | "analyze_instrument"
            | "get_agent_guide"
            | "get_mixer_state"
            | "get_routing"
    )
}

/// Tools that never change the in-memory module: read-only inspection and
/// analysis plus file exports (which write to disk only). Live MCP/AI bridges
/// use this to avoid committing a module snapshot or recording an undo step.
pub fn is_stateless_tool(name: &str) -> bool {
    is_read_only_tool(name)
        || matches!(
            name,
            "export_wav"
                | "export_stems"
                | "export_midi"
                | "export_loop"
                | "export_preview"
                | "generate_sfx_pack"
        )
}

/// Complete MCP tool schema list exposed by `loomtrak-studio mcp` and in-app AI Assist.
pub fn tool_definitions() -> Json {
    tool_definitions_for_profile(ToolProfile::Full)
}

/// Tool schema list filtered for a [`ToolProfile`].
pub fn tool_definitions_for_profile(profile: ToolProfile) -> Json {
    let mut tools = Vec::new();
    tools.push(tool_def(
        "search_tools",
        "Search all available LoomTrak Studio tools by keyword and return matching tool names with full schemas. Use when a needed tool is not in the compact list.",
        vec![
            ("query", prop("string", "Case-insensitive keyword matching tool name or description (e.g. 'slice', 'routing', 'sid', 'export').")),
            ("limit", prop_int_range("Max matching tools to return (default 8).", 1, 25)),
        ],
        vec!["query"],
    ));
    tools.extend(crate::agent_schemas_inspect::tool_defs());
    tools.extend(crate::agent_schemas_core::tool_defs());
    tools.extend(crate::agent_schemas_ext::tool_defs());
    tools.extend(crate::agent_schemas_music::tool_defs());
    tools.push(tool_def(
        "undo",
        "Revert the last AI/GUI edit.",
        vec![],
        vec![],
    ));
    tools.push(tool_def(
        "redo",
        "Re-apply the last undone edit (--live GUI mode).",
        vec![],
        vec![],
    ));
    if matches!(profile, ToolProfile::Core) {
        tools.retain(|t| {
            t.get("name")
                .and_then(Json::as_str)
                .is_some_and(is_core_tool)
        });
    }
    Json::Array(tools)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::Json;

    #[test]
    fn new_tools_are_schema_listed_and_classified() {
        let defs = tool_definitions();
        let arr = defs.as_array().unwrap();
        let names: Vec<&str> = arr
            .iter()
            .filter_map(|t| t.get("name").and_then(Json::as_str))
            .collect();
        let mut uniq = names.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), names.len(), "duplicate tool names");
        assert!(
            arr.len() >= 60,
            "expected at least 60 tools, got {}",
            arr.len()
        );
        for name in [
            "get_agent_guide",
            "list_audio_files",
            "get_mixer_state",
            "analyze_mix",
            "analyze_spectrum",
            "analyze_masking",
            "analyze_clipping",
            "compare_stems",
            "analyze_arrangement",
            "batch_transform",
            "arrange_song",
            "edit_arrangement",
            "slice_sample",
            "render_to_sample",
            "remove_instruments",
            "export_midi",
            "get_routing",
            "set_routing",
            "set_automation",
            "write_track",
            "analyze_composition",
            "create_starter",
            "create_grid_kit",
            "create_sid_kit",
            "create_grid_from_sid_presets",
            "generate_drums",
            "get_grid",
            "set_grid_column_instrument",
            "replace_instrument",
        ] {
            assert!(names.contains(&name), "missing schema for {name}");
            assert!(
                arr.iter()
                    .find(|t| t.get("name").and_then(Json::as_str) == Some(name))
                    .and_then(|t| t.get("description"))
                    .and_then(Json::as_str)
                    .is_some_and(|d| !d.is_empty()),
                "empty description for {name}"
            );
        }
        for read in [
            "get_agent_guide",
            "list_audio_files",
            "get_mixer_state",
            "analyze_mix",
            "analyze_spectrum",
            "analyze_masking",
            "analyze_clipping",
            "compare_stems",
            "analyze_arrangement",
            "analyze_composition",
            "critique_song",
            "get_grid",
            "get_routing",
        ] {
            assert!(is_read_only_tool(read), "{read} should be read-only");
            assert!(is_stateless_tool(read), "{read} should be stateless");
        }
        for mutating in [
            "set_routing",
            "set_automation",
            "batch_transform",
            "transform_pattern",
            "arrange_song",
            "edit_arrangement",
            "slice_sample",
            "render_to_sample",
            "remove_instruments",
            "edit_sample",
            "write_track",
            "create_starter",
            "create_grid_kit",
            "create_sid_kit",
            "create_grid_from_sid_presets",
            "generate_drums",
            "set_grid_column_instrument",
            "replace_instrument",
        ] {
            assert!(
                !is_read_only_tool(mutating),
                "{mutating} must not be read-only"
            );
            assert!(!is_stateless_tool(mutating), "{mutating} must be stateful");
        }
        assert!(is_stateless_tool("export_midi"));
        assert!(!is_stateless_tool("save_song"));
    }
}
