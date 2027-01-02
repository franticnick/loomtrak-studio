//! Sample editor state and action handling.

use super::*;

/// Waveform viewport, gesture and sample-map state owned by the Sample screen.
pub struct SampleEditorState {
    pub wave_sel: Option<(usize, usize)>,
    /// Active inspector tab in the Sample editor.
    pub tab: SampleTab,
    /// Waveform zoom factor (1 = whole sample; see SAMPLE_ZOOM_STEPS).
    pub zoom: usize,
    /// First visible frame of a zoomed waveform view.
    pub view_start: usize,
    // SAMPLE MAP mouse gesture (click cycles one cell; drag paints selected sample).
    pub map_drag_active: bool,
    pub map_drag_moved: bool,
    pub map_drag_changed: bool,
    pub map_drag_before: Option<Module>,
}

impl Default for SampleEditorState {
    fn default() -> Self {
        Self {
            wave_sel: None,
            tab: SampleTab::Edit,
            zoom: 1,
            view_start: 0,
            map_drag_active: false,
            map_drag_moved: false,
            map_drag_changed: false,
            map_drag_before: None,
        }
    }
}

impl App {
    pub(crate) fn handle_sample_action(&mut self, action: Action) -> Result<(), Action> {
        match action {
            Action::ToggleSamplePreview => self.toggle_sample_preview(),
            Action::PreviewScrub => {
                self.set_status("Preview waveform: click/drag playhead, Space plays/pauses")
            }
            Action::OpenSampleRender => self.open_sample_render(),
            Action::SampleRenderScope(scope) => self.sample_render_set_scope(scope),
            Action::SampleRenderChannel(delta) => self.sample_render_step_channel(delta),
            Action::SampleRenderSetTarget(new) => self.sample_render_set_target(new),
            Action::SampleRenderToggleNormalize => self.sample_render_toggle_normalize(),
            Action::SampleRenderConfirm => self.sample_render_confirm(),
            Action::SampleRenderCancel => self.sample_render_cancel(),
            Action::OpenSampleSlice => self.open_sample_slice(),
            Action::SliceMode(idx) => self.slice_set_mode(idx),
            Action::SliceSensitivityKnob => {}
            Action::SlicePreviewToggle => self.slice_preview_toggle(),
            Action::SliceMaxSlices(delta) => self.slice_step_max_slices(delta),
            Action::SliceGridDiv(delta) => self.slice_step_grid_div(delta),
            Action::SliceEqualParts(delta) => self.slice_step_equal_parts(delta),
            Action::SliceToggleRegion => self.slice_toggle_region(),
            Action::SliceToggleNormalize => self.slice_toggle_normalize(),
            Action::SliceToggleZeroSnap => self.slice_toggle_zero_snap(),
            Action::SliceToggleEdgeFade => self.slice_toggle_edge_fade(),
            Action::SliceRemove => self.slice_remove_selected(),
            Action::SliceDestination(dest) => self.slice_set_destination(dest),
            Action::SliceToggleCreateGrid => self.slice_toggle_create_grid(),
            Action::SliceConfirm => self.slice_confirm(),
            Action::SliceCancel => self.slice_cancel(),
            Action::SamplePrev => {
                let count = self
                    .lock()
                    .module
                    .instruments
                    .get(self.selected_instrument.saturating_sub(1) as usize)
                    .map(|i| i.samples.len())
                    .unwrap_or(0);
                if count > 0 {
                    let n = if self.selected_sample == 0 {
                        count - 1
                    } else {
                        self.selected_sample - 1
                    };
                    self.select_sample_previewing(n);
                }
            }
            Action::SampleNext => {
                let count = self
                    .lock()
                    .module
                    .instruments
                    .get(self.selected_instrument.saturating_sub(1) as usize)
                    .map(|i| i.samples.len())
                    .unwrap_or(0);
                if count > 0 {
                    let n = (self.selected_sample + 1) % count;
                    self.select_sample_previewing(n);
                }
            }
            Action::SampleSelect(i) => self.click_layer_row(i),
            Action::SampleImport => {
                self.screen = Screen::Instrument;
                self.open_file_browser(FileMode::ImportSample);
            }
            Action::SampleNew => self.open_new_layer_dialog(),
            Action::SampleDuplicate => self.duplicate_sample(),
            Action::SampleMapAll => self.sample_map_assign_all(),
            Action::SampleDelete => {
                let has_sample = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.module
                        .instruments
                        .get(self.selected_instrument.saturating_sub(1) as usize)
                        .map(|i| self.selected_sample < i.samples.len())
                        .unwrap_or(false)
                };
                if has_sample {
                    self.dialog = Some(Dialog::Confirm {
                        title: "Delete sample".into(),
                        message: "Delete the selected sample from this instrument?".into(),
                        action: ConfirmAction::DeleteSample,
                    });
                }
            }
            Action::SampleLoopCycle => {
                let ins_idx = self.selected_instrument.saturating_sub(1) as usize;
                let smp_idx = self.selected_sample;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                let before = eng.module.clone();
                let mut changed = false;
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(s) = ins.samples.get_mut(smp_idx) {
                        let len = s.frames() as u32;
                        let old_type = s.loop_type;
                        s.loop_type = match s.loop_type {
                            LoopType::None => {
                                if s.loop_length < 2 && len >= 2 {
                                    s.loop_start = 0;
                                    s.loop_length = len;
                                }
                                if s.loop_length >= 2 {
                                    LoopType::Forward
                                } else {
                                    LoopType::None
                                }
                            }
                            LoopType::Forward => {
                                if s.loop_length >= 2 {
                                    LoopType::PingPong
                                } else {
                                    LoopType::None
                                }
                            }
                            LoopType::PingPong => {
                                s.loop_start = 0;
                                s.loop_length = 0;
                                LoopType::None
                            }
                        };
                        if s.loop_type == LoopType::None {
                            s.loop_start = 0;
                            s.loop_length = 0;
                        }
                        if s.loop_type != old_type {
                            eng.module.modified = true;
                            changed = true;
                        }
                    }
                }
                drop(eng);
                if changed {
                    self.record_module_undo_labeled(before, "sample loop type");
                }
            }
            Action::SampleBitsCycle => {
                let ins_idx = self.selected_instrument.saturating_sub(1) as usize;
                let smp_idx = self.selected_sample;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                let before = eng.module.clone();
                let mut changed = false;
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(s) = ins.samples.get_mut(smp_idx) {
                        s.bits = if s.bits == 8 { 16 } else { 8 };
                        eng.module.modified = true;
                        changed = true;
                    }
                }
                drop(eng);
                if changed {
                    self.record_module_undo_labeled(before, "sample bit depth");
                }
            }
            Action::SampleNormalize => self.sample_op(SampleOp::Normalize),
            Action::SampleReverse => self.sample_op(SampleOp::Reverse),
            Action::SampleCrop => self.sample_op(SampleOp::Crop),
            Action::SampleSilence => self.sample_op(SampleOp::Silence),
            Action::SampleFadeIn => self.sample_op(SampleOp::FadeIn),
            Action::SampleFadeOut => self.sample_op(SampleOp::FadeOut),
            Action::SampleAmpUp => self.sample_op(SampleOp::AmpUp),
            Action::SampleAmpDown => self.sample_op(SampleOp::AmpDown),
            Action::SampleLoopSel => self.sample_op(SampleOp::LoopSel),
            Action::SampleLoopOff => self.sample_op(SampleOp::LoopOff),
            Action::SampleClearSel => self.sample_op(SampleOp::ClearSel),
            Action::SampleStereoMono => self.sample_op(SampleOp::StereoMono),
            Action::SampleSwapChannels => self.sample_op(SampleOp::SwapChannels),
            Action::SampleMsEncode => self.sample_op(SampleOp::MsEncode),
            Action::SampleMsDecode => self.sample_op(SampleOp::MsDecode),
            Action::SampleNarrow => self.sample_op(SampleOp::Narrow),
            Action::SampleWiden => self.sample_op(SampleOp::Widen),
            Action::SampleTrim => self.sample_op(SampleOp::Trim),
            Action::SampleTab(idx) => self.sample_set_tab(idx),
            Action::SampleZoom(dir) => self.sample_zoom_step(dir),
            Action::SampleZoomFit => self.sample_zoom_fit(),
            Action::SampleScroll(steps) => self.sample_scroll_view(steps),
            other => return Err(other),
        }
        Ok(())
    }
}
