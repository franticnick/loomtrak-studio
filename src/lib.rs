//! LoomTrak Studio: a modern music tracker studio with legacy tracker support
//! — built from scratch in Rust.
//!
//! Compose and arrange native `.ltstudio` songs in a native GPU editor, with
//! legacy XM, ProTracker MOD, S3M, IT and C64 SID/PSID import into editable
//! native projects, Sound Lab (including the built-in Studio synth with dual
//! LFOs), Live Jam, and WAV/MIDI export.

pub mod acid;
pub mod agent_api;
pub mod ai_assist;
pub mod audio;
pub mod audio_pack;
pub mod audiofile;
pub mod demo;
pub mod drumsynth;
pub mod engine;
pub mod error;
pub mod grid;
pub mod it;
pub mod json;
pub mod master_fx;
pub mod mcp;
pub mod mcp_bridge;
pub mod midi;
pub mod midi_export;
pub mod mix_analysis;
pub mod mix_state;
pub mod model;
pub mod modfile;
pub mod music_theory;
pub mod preset_store;
pub mod project;
pub mod recorder;
pub mod resample;
pub mod routing;
pub mod s3m;
pub mod sample_edit;
pub mod sid;
pub mod sidfile;
pub mod starter;
pub mod studio_synth;
pub mod synth;
pub mod text;
pub mod timbre;
pub mod ui;
pub mod ui_gpu;
pub mod updater;
pub mod wav;
pub mod wavexport;
pub mod xm;

use std::path::Path;

use error::{Ft2Error, Result};
use model::Module;

pub use project::{write_file_atomic, write_file_atomic_private};

/// Run worker-thread code with panic isolation. Returns `Ok(f())` or, if `f`
/// panics while unwinding, returns `Err("<label> panicked: <message>")` so the
/// worker can still report failure over its channel instead of leaving the UI
/// waiting on a disconnected or silent worker.
pub(crate) fn catch_worker<F, T>(label: &str, f: F) -> std::result::Result<T, String>
where
    F: FnOnce() -> T,
{
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).map_err(|payload| {
        let msg = if let Some(s) = payload.downcast_ref::<&str>() {
            (*s).to_string()
        } else if let Some(s) = payload.downcast_ref::<String>() {
            s.clone()
        } else {
            "unknown panic payload".to_string()
        };
        format!("{label} failed with a panic: {msg}")
    })
}

/// Load an XM, MOD, S3M, IT, C64 SID (PSID) or native LoomTrak Studio project
/// module, sniffing the file content rather than trusting only the extension.
pub fn load_module(path: &Path) -> Result<Module> {
    load_module_with_notes(path).map(|(m, _)| m)
}

/// Like [`load_module`], but also returns notes about lossy conversions made
/// while importing S3M/IT/SID modules (empty for XM, MOD and projects).
pub fn load_module_with_notes(path: &Path) -> Result<(Module, Vec<String>)> {
    let data = std::fs::read(path)?;
    if !project::is_project_data(&data)
        && (project::is_project_path(path) || data.starts_with(b"LOOMTRAK"))
    {
        return Err(Ft2Error::Format(format!(
            "{}: invalid or damaged LoomTrak Studio project file (bad or missing header magic)",
            path.display()
        )));
    }
    let (mut m, notes) = parse_module_bytes(&data).map_err(|e| match e {
        Ft2Error::Format(msg) if msg == NOT_A_MODULE => Ft2Error::Format(format!(
            "{}: not an XM, MOD, S3M, IT, SID or LoomTrak Studio module",
            path.display()
        )),
        other => other,
    })?;
    m.path = Some(path.to_path_buf());
    m.modified = false;
    Ok((m, notes))
}

const NOT_A_MODULE: &str = "not an XM, MOD, S3M, IT, SID or LoomTrak Studio module";

/// Parse module bytes of any supported format (content sniffing).
pub fn parse_module_bytes(data: &[u8]) -> Result<(Module, Vec<String>)> {
    if project::is_project_data(data) {
        return Ok((project::parse_project(data)?, Vec::new()));
    }
    if data.starts_with(b"PSID") || data.starts_with(b"RSID") {
        return sidfile::import_sid(data, None);
    }
    if data.len() >= 17 && &data[0..17] == b"Extended Module: " {
        return xm::parse_xm_with_notes(data);
    }
    if it::is_it_data(data) {
        return it::parse_it_with_notes(data);
    }
    if s3m::is_s3m_data(data) {
        return s3m::parse_s3m_with_notes(data);
    }
    if data.len() >= 1084 {
        return Ok((modfile::parse_mod(data)?, Vec::new()));
    }
    Err(Ft2Error::Format(NOT_A_MODULE.into()))
}

/// Source format of a module file, judged by its extension (used to decide
/// whether a quick save may overwrite it in place).
pub fn path_is_native_save_format(path: &Path) -> bool {
    project::is_project_path(path)
}

#[cfg(test)]
mod lib_tests {
    #[test]
    fn catch_worker_converts_panics_to_error_strings() {
        let ok: Result<i32, String> = crate::catch_worker("demo", || 21 * 2);
        assert_eq!(ok.unwrap(), 42);
        let err: Result<(), String> = crate::catch_worker("demo worker", || panic!("boom {}", 7));
        assert_eq!(err.unwrap_err(), "demo worker failed with a panic: boom 7");
    }

    #[test]
    fn damaged_ltstudio_header_magic_reports_project_error_not_mod() {
        let dir = std::env::temp_dir().join(format!(
            "loomtrak_bad_magic_ltstudio_{}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("broken.ltstudio");
        let mut bytes = crate::project::encode_project(&crate::model::Module::new(4)).unwrap();
        bytes[0..4].copy_from_slice(b"XXXX");
        std::fs::write(&path, &bytes).unwrap();
        let err = crate::load_module_with_notes(&path)
            .unwrap_err()
            .to_string();
        assert!(err.contains("damaged LoomTrak Studio project"), "{err}");
        assert!(!err.contains("MOD signature"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
