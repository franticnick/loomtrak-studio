//! Mixer state, channel routing, send buses, ducking, automation and macro
//! tools for `AgentSession`.

use crate::agent_api::AgentSession;
use crate::json::Json;
use crate::model::{
    sanitize_channel_fx_order, AutomationLane, AutomationParam, AutomationPoint, MacroTarget,
    MacroTargetKind, DEFAULT_CHANNEL_FX_ORDER, DUCK_OFF, FX_STAGE_COUNT, FX_STAGE_DRIVE,
    FX_STAGE_DUCK, FX_STAGE_EQ, FX_STAGE_HPF, FX_STAGE_LPF, MAX_AUTOMATION_LANES,
    MAX_AUTOMATION_POINTS, MAX_MACROS,
};

impl AgentSession {
    pub(crate) fn get_mixer_state(&self, _args: &Json) -> Result<Json, String> {
        let ch_count = self.module.channels.min(crate::model::MAX_CHANNELS);
        let channels: Vec<Json> = (0..ch_count)
            .map(|ch| {
                Json::obj(vec![
                    ("ch", Json::int(ch as i64)),
                    (
                        "volume",
                        Json::int(self.mix.channel_volume.get(ch).copied().unwrap_or(100) as i64),
                    ),
                    (
                        "pan",
                        Json::int(self.mix.channel_pan.get(ch).copied().unwrap_or(128) as i64),
                    ),
                    (
                        "width",
                        Json::int(self.mix.channel_width.get(ch).copied().unwrap_or(100) as i64),
                    ),
                    (
                        "mute",
                        Json::Bool(self.mix.mute.get(ch).copied().unwrap_or(false)),
                    ),
                    (
                        "solo",
                        Json::Bool(self.mix.solo.get(ch).copied().unwrap_or(false)),
                    ),
                ])
            })
            .collect();
        Ok(Json::obj(vec![
            ("master_volume", Json::int(self.mix.master_volume as i64)),
            ("limiter_enabled", Json::Bool(self.limiter_enabled)),
            (
                "limiter_ceiling_db",
                Json::Number((self.limiter_ceiling_db * 100.0).round() / 100.0),
            ),
            ("channels", Json::Array(channels)),
            (
                "note",
                Json::str(
                    "volume 0..200 (100=unity), pan 0..255 (128=center), width 0..200 (100=normal). Stored per song in .ltstudio (MIXS); --live also reflects the GUI mixer/limiter and global_volume/swing.",
                ),
            ),
        ]))
    }

    pub(crate) fn routing_json(&self) -> Json {
        let m = &self.module;
        let ch_count = m.channels.max(1);
        let channels: Vec<Json> = (0..ch_count)
            .map(|ch| {
                let d = m.channel_duck[ch].sanitized();
                let src = d.source_channel(ch_count);
                Json::obj(vec![
                    ("ch", Json::int(ch as i64)),
                    ("send_a", Json::int(m.channel_send_a[ch] as i64)),
                    ("send_b", Json::int(m.channel_send_b[ch] as i64)),
                    ("filter", Json::int(m.channel_filter[ch] as i64)),
                    ("hpf", Json::int(m.channel_hpf[ch] as i64)),
                    ("drive", Json::int(m.channel_drive[ch] as i64)),
                    ("eq_low", Json::int(m.channel_eq_low[ch] as i64)),
                    ("eq_mid", Json::int(m.channel_eq_mid[ch] as i64)),
                    ("eq_high", Json::int(m.channel_eq_high[ch] as i64)),
                    (
                        "duck_source",
                        src.map(|s| Json::int(s as i64)).unwrap_or(Json::Null),
                    ),
                    ("duck_depth", Json::int(d.depth as i64)),
                    ("duck_release_ms", Json::int(d.release_ms as i64)),
                    (
                        "fx_order",
                        Json::Array(
                            sanitize_channel_fx_order(m.channel_fx_order[ch])
                                .iter()
                                .map(|&s| Json::str(fx_stage_name(s)))
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect();
        let delay = m.send_buses.delay.sanitized();
        let reverb = m.send_buses.reverb.sanitized();
        let delay_eff_ms = if delay.sync {
            crate::master_fx::synced_delay_ms(delay.div, m.bpm).round()
        } else {
            delay.ms as f32
        };
        let buses = Json::obj(vec![
            (
                "delay",
                Json::obj(vec![
                    ("enabled", Json::Bool(delay.enabled)),
                    ("sync", Json::Bool(delay.sync)),
                    ("div", Json::int(delay.div as i64)),
                    ("ms", Json::int(delay.ms as i64)),
                    ("effective_ms", Json::int(delay_eff_ms.round() as i64)),
                    ("feedback", Json::int(delay.feedback as i64)),
                    ("tone", Json::int(delay.tone as i64)),
                    ("return_level", Json::int(delay.return_level as i64)),
                ]),
            ),
            (
                "reverb",
                Json::obj(vec![
                    ("enabled", Json::Bool(reverb.enabled)),
                    ("size", Json::int(reverb.size as i64)),
                    ("damp", Json::int(reverb.damp as i64)),
                    ("predelay", Json::int(reverb.predelay as i64)),
                    ("return_level", Json::int(reverb.return_level as i64)),
                ]),
            ),
        ]);
        let automation: Vec<Json> = m
            .automation
            .iter()
            .map(|lane| {
                Json::obj(vec![
                    ("ch", Json::int(lane.channel as i64)),
                    ("param", Json::str(automation_param_name(lane.param))),
                    (
                        "points",
                        Json::Array(
                            lane.points
                                .iter()
                                .map(|p| {
                                    Json::obj(vec![
                                        ("row", Json::int(p.row as i64)),
                                        ("value", Json::int(p.value as i64)),
                                        ("curve", Json::int(p.curve as i64)),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect();
        let macros: Vec<Json> = m
            .macros
            .iter()
            .enumerate()
            .map(|(i, mac)| {
                let t = mac.target.sanitized();
                Json::obj(vec![
                    ("index", Json::int(i as i64)),
                    ("value", Json::int(mac.value.min(100) as i64)),
                    ("target", Json::str(macro_target_string(t))),
                    ("target_kind", Json::str(macro_kind_name(t.kind))),
                    ("target_index", Json::int(t.index as i64)),
                    ("target_label", Json::str(t.label())),
                ])
            })
            .collect();
        let midi_map: Vec<Json> = m
            .midi_map
            .iter()
            .map(|map| {
                let t = map.target.sanitized();
                let target = match t {
                    crate::model::MidiTarget::MasterFx(k) => format!("mfx:{k}"),
                    crate::model::MidiTarget::Macro(i) => format!("macro:{i}"),
                };
                Json::obj(vec![
                    ("channel", Json::int(map.channel as i64)),
                    ("controller", Json::int(map.controller as i64)),
                    ("target", Json::str(target)),
                ])
            })
            .collect();
        Json::obj(vec![
            ("channels", Json::Array(channels)),
            ("buses", buses),
            ("automation", Json::Array(automation)),
            ("macros", Json::Array(macros)),
            ("midi_map", Json::Array(midi_map)),
            (
                "note",
                Json::str(
                    "Channel indices are 0-based. send_a/send_b/filter/hpf/drive/duck_depth are 0..100; filter 100 = open, hpf 0 = off, drive 0 = off; eq_low/eq_mid/eq_high are -12..12 dB; duck_source null = off; release in ms; fx_order is a permutation of [duck,lpf,hpf,eq,drive]. Automation points use absolute song rows, hold first/last values, and support segment curve tension (-100..100, 0=linear, +=ease-out, -=ease-in). Macro target strings: none, mfx:0..11, send_a:ch, send_b:ch, filter:ch, return:0|1, duck:ch.",
                ),
            ),
        ])
    }

    pub(crate) fn get_routing(&self, _args: &Json) -> Result<Json, String> {
        Ok(self.routing_json())
    }

    pub(crate) fn set_routing(&mut self, args: &Json) -> Result<Json, String> {
        let mut next = self.module.clone();
        let ch_count = next.channels.max(1);
        let mut touched = false;

        if let Some(value) = args.get("channels") {
            let list = value
                .as_array()
                .ok_or("'channels' must be an array of channel objects")?;
            for item in list {
                let ch = item
                    .get("ch")
                    .and_then(Json::as_usize)
                    .ok_or("each channel entry needs 0-based 'ch'")?;
                if ch >= ch_count {
                    return Err(format!(
                        "channel {ch} out of range (song has {ch_count} channels)"
                    ));
                }
                if let Some(v) = item.get("send_a").and_then(Json::as_i64) {
                    next.channel_send_a[ch] = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = item.get("send_b").and_then(Json::as_i64) {
                    next.channel_send_b[ch] = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = item.get("filter").and_then(Json::as_i64) {
                    next.channel_filter[ch] = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = item.get("hpf").and_then(Json::as_i64) {
                    next.channel_hpf[ch] = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = item.get("drive").and_then(Json::as_i64) {
                    next.channel_drive[ch] = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = item.get("eq_low").and_then(Json::as_f64) {
                    next.channel_eq_low[ch] = v.round().clamp(-12.0, 12.0) as i8;
                    touched = true;
                }
                if let Some(v) = item.get("eq_mid").and_then(Json::as_f64) {
                    next.channel_eq_mid[ch] = v.round().clamp(-12.0, 12.0) as i8;
                    touched = true;
                }
                if let Some(v) = item.get("eq_high").and_then(Json::as_f64) {
                    next.channel_eq_high[ch] = v.round().clamp(-12.0, 12.0) as i8;
                    touched = true;
                }
                if let Some(v) = item.get("duck_source") {
                    let src = if v
                        .as_str()
                        .is_some_and(|s| matches!(s.to_ascii_lowercase().as_str(), "off" | "none"))
                    {
                        DUCK_OFF
                    } else if let Some(n) = v.as_i64() {
                        if n < 0 {
                            DUCK_OFF
                        } else if (n as usize) < ch_count {
                            n as usize
                        } else {
                            return Err(format!(
                                "duck_source {n} out of range (use -1/'off' or 0..{})",
                                ch_count - 1
                            ));
                        }
                    } else {
                        return Err("duck_source must be a channel number, -1 or 'off'".into());
                    };
                    next.channel_duck[ch].source = src;
                    touched = true;
                }
                if let Some(v) = item.get("duck_depth").and_then(Json::as_i64) {
                    next.channel_duck[ch].depth = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = item.get("duck_release").and_then(Json::as_i64) {
                    next.channel_duck[ch].release_ms = v.clamp(10, 2000) as u16;
                    touched = true;
                }
                if let Some(v) = item.get("fx_order") {
                    next.channel_fx_order[ch] = parse_fx_order(v)?;
                    touched = true;
                }
            }
        }

        if let Some(buses) = args.get("buses") {
            if let Some(delay) = buses.get("delay") {
                if let Some(v) = delay.get("enabled").and_then(Json::as_bool) {
                    next.send_buses.delay.enabled = v;
                    touched = true;
                }
                if let Some(v) = delay.get("sync").and_then(Json::as_bool) {
                    next.send_buses.delay.sync = v;
                    touched = true;
                }
                if let Some(v) = delay.get("div").and_then(Json::as_i64) {
                    next.send_buses.delay.div = v.clamp(0, 5) as u8;
                    touched = true;
                }
                if let Some(v) = delay.get("ms").and_then(Json::as_i64) {
                    next.send_buses.delay.ms = v.clamp(40, 1500) as u16;
                    touched = true;
                }
                if let Some(v) = delay.get("feedback").and_then(Json::as_i64) {
                    next.send_buses.delay.feedback = v.clamp(0, 92) as u8;
                    touched = true;
                }
                if let Some(v) = delay.get("tone").and_then(Json::as_i64) {
                    next.send_buses.delay.tone = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = delay.get("return_level").and_then(Json::as_i64) {
                    next.send_buses.delay.return_level = v.clamp(0, 100) as u8;
                    touched = true;
                }
            }
            if let Some(reverb) = buses.get("reverb") {
                if let Some(v) = reverb.get("enabled").and_then(Json::as_bool) {
                    next.send_buses.reverb.enabled = v;
                    touched = true;
                }
                if let Some(v) = reverb.get("size").and_then(Json::as_i64) {
                    next.send_buses.reverb.size = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = reverb.get("damp").and_then(Json::as_i64) {
                    next.send_buses.reverb.damp = v.clamp(0, 100) as u8;
                    touched = true;
                }
                if let Some(v) = reverb.get("predelay").and_then(Json::as_i64) {
                    next.send_buses.reverb.predelay = v.clamp(0, 80) as u8;
                    touched = true;
                }
                if let Some(v) = reverb.get("return_level").and_then(Json::as_i64) {
                    next.send_buses.reverb.return_level = v.clamp(0, 100) as u8;
                    touched = true;
                }
            }
        }

        if let Some(value) = args.get("macros") {
            let list = value
                .as_array()
                .ok_or("'macros' must be an array of macro objects")?;
            for item in list {
                let idx = item
                    .get("index")
                    .and_then(Json::as_usize)
                    .ok_or("each macro entry needs 0-based 'index'")?;
                if idx >= MAX_MACROS {
                    return Err(format!(
                        "macro index {idx} out of range (0..{})",
                        MAX_MACROS - 1
                    ));
                }
                let old = next.macros[idx];
                let mut new_target = old.target.sanitized();
                if let Some(t) = item.get("target") {
                    let s = t.as_str().ok_or("macro 'target' must be a string")?;
                    new_target = parse_macro_target(s, next.channels)?;
                } else if let Some(k) = item.get("target_kind") {
                    let s = k.as_str().ok_or("macro 'target_kind' must be a string")?;
                    let kind = parse_macro_kind(s)?;
                    let index = item
                        .get("target_index")
                        .and_then(Json::as_usize)
                        .unwrap_or(0);
                    let count = kind.target_count_for(next.channels);
                    if index >= count {
                        return Err(format!(
                            "target_index {index} out of range for {} (0..{})",
                            kind.label(),
                            count.saturating_sub(1)
                        ));
                    }
                    new_target = MacroTarget { kind, index };
                }
                let new_value = item
                    .get("value")
                    .map(|v| {
                        v.as_i64()
                            .map(|n| n.clamp(0, 100) as u8)
                            .ok_or("macro 'value' must be a number".to_string())
                    })
                    .transpose()?;
                let mut updated = old;
                updated.target = new_target;
                if let Some(v) = new_value {
                    updated.value = v;
                }
                if updated != old {
                    next.macros[idx] = updated;
                    next.apply_macro(idx);
                    touched = true;
                }
            }
        }

        if !touched {
            return Err(
                "set_routing: provide at least one of 'channels', 'buses' or 'macros'".into(),
            );
        }
        next.sanitize();
        self.push_undo("AI: set routing");
        next.modified = true;
        self.module = next;
        Ok(self.routing_json())
    }

    pub(crate) fn set_automation(&mut self, args: &Json) -> Result<Json, String> {
        let mut next = self.module.clone();
        let ch_count = next.channels.max(1);
        let clear = args.get("clear").and_then(Json::as_bool).unwrap_or(false);
        let replace = args.get("replace").and_then(Json::as_bool).unwrap_or(false);
        let mut touched = false;
        if clear || replace {
            next.automation.clear();
            touched = true;
        }
        if let Some(value) = args.get("lanes") {
            let list = value
                .as_array()
                .ok_or("'lanes' must be an array of automation lane objects")?;
            for item in list {
                let ch = item
                    .get("ch")
                    .and_then(Json::as_usize)
                    .ok_or("each lane needs 0-based 'ch'")?;
                if ch >= ch_count {
                    return Err(format!(
                        "lane channel {ch} out of range (song has {ch_count} channels)"
                    ));
                }
                let param_str = item
                    .get("param")
                    .and_then(Json::as_str)
                    .ok_or("each lane needs 'param' (volume|pan|filter|pwm|hpf)")?;
                let param = parse_automation_param(param_str)?;
                let pts = item
                    .get("points")
                    .and_then(Json::as_array)
                    .ok_or("each lane needs a 'points' array")?;
                if pts.len() > MAX_AUTOMATION_POINTS {
                    return Err(format!(
                        "too many automation points ({} > {MAX_AUTOMATION_POINTS})",
                        pts.len()
                    ));
                }
                let mut points = Vec::with_capacity(pts.len());
                for p in pts {
                    let (row, val_v, curve_v) = if let Some(pair) = p.as_array() {
                        if pair.len() != 2 && pair.len() != 3 {
                            return Err(
                                "point arrays must be [row, value] or [row, value, curve]".into()
                            );
                        }
                        let r = pair[0]
                            .as_u64()
                            .filter(|&r| r <= u32::MAX as u64)
                            .ok_or("point row must be 0..4294967295")?;
                        (r, &pair[1], pair.get(2))
                    } else if let Some(order_v) = p.get("order") {
                        let order = order_v
                            .as_usize()
                            .ok_or("point 'order' must be a non-negative integer")?;
                        if order >= next.orders.len() {
                            return Err(format!(
                                "point order {order} out of range (song has {} order(s))",
                                next.orders.len()
                            ));
                        }
                        let mut base_row: u64 = 0;
                        for slot in 0..order {
                            base_row = base_row.saturating_add(
                                next.pattern_at(next.pattern_for_order(slot))
                                    .map(|pat| pat.rows as u64)
                                    .unwrap_or(0),
                            );
                        }
                        let pat_rows = next
                            .pattern_at(next.pattern_for_order(order))
                            .map(|pat| pat.rows as u64)
                            .unwrap_or(0);
                        let rel_row = match p.get("row") {
                            Some(rv) => rv
                                .as_u64()
                                .ok_or("point 'row' must be a non-negative integer")?,
                            None => 0,
                        };
                        if pat_rows > 0 && rel_row >= pat_rows {
                            return Err(format!(
                                "point row {rel_row} out of range for order {order} ({pat_rows} row(s))"
                            ));
                        }
                        let abs_row = base_row.saturating_add(rel_row);
                        if abs_row > u32::MAX as u64 {
                            return Err("computed automation row exceeds u32::MAX".into());
                        }
                        let val = p.get("value").ok_or("point needs 'value'")?;
                        (abs_row, val, p.get("curve"))
                    } else if let Some(v) = p.get("row") {
                        let r = v
                            .as_u64()
                            .filter(|&r| r <= u32::MAX as u64)
                            .ok_or("point row must be 0..4294967295")?;
                        let val = p.get("value").ok_or("point needs 'value'")?;
                        (r, val, p.get("curve"))
                    } else {
                        return Err(
                            "points must be [row, value, curve?], {row, value, curve?}, or {order, row?, value, curve?}"
                                .into(),
                        );
                    };
                    let raw = val_v
                        .as_i64()
                        .ok_or("point value must be a number 0..100")?;
                    if !(0..=100).contains(&raw) {
                        return Err(format!("point value {raw} out of range 0..100"));
                    }
                    let curve = match curve_v {
                        None | Some(Json::Null) => 0i8,
                        Some(cv) => {
                            let c = cv
                                .as_i64()
                                .ok_or("point curve must be an integer -100..100")?;
                            if !(-100..=100).contains(&c) {
                                return Err(format!("point curve {c} out of range -100..100"));
                            }
                            c as i8
                        }
                    };
                    points.push(AutomationPoint {
                        row: row as u32,
                        value: raw as u8,
                        curve,
                    });
                }
                let lane = AutomationLane {
                    channel: ch,
                    param,
                    points,
                }
                .sanitized();
                if let Some(existing) = next
                    .automation
                    .iter_mut()
                    .find(|l| l.channel == lane.channel && l.param == lane.param)
                {
                    *existing = lane;
                } else {
                    if next.automation.len() >= MAX_AUTOMATION_LANES {
                        return Err(format!(
                            "automation lane limit reached ({MAX_AUTOMATION_LANES})"
                        ));
                    }
                    next.automation.push(lane);
                }
                touched = true;
            }
        }
        if !touched {
            return Err("set_automation: provide 'lanes' and/or clear/replace".into());
        }
        next.sanitize();
        self.push_undo("AI: set automation");
        next.modified = true;
        self.module = next;
        Ok(self.routing_json())
    }
}

fn fx_stage_name(stage: u8) -> &'static str {
    match stage {
        FX_STAGE_DUCK => "duck",
        FX_STAGE_LPF => "lpf",
        FX_STAGE_HPF => "hpf",
        FX_STAGE_EQ => "eq",
        FX_STAGE_DRIVE => "drive",
        _ => "unknown",
    }
}

fn parse_fx_stage(s: &str) -> Result<u8, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "duck" | "sidechain" => Ok(FX_STAGE_DUCK),
        "lpf" | "filter" | "lowpass" => Ok(FX_STAGE_LPF),
        "hpf" | "highpass" => Ok(FX_STAGE_HPF),
        "eq" => Ok(FX_STAGE_EQ),
        "drive" | "drv" => Ok(FX_STAGE_DRIVE),
        other => Err(format!(
            "unknown fx_order stage '{other}' (use duck|lpf|hpf|eq|drive)"
        )),
    }
}

fn parse_fx_order(v: &Json) -> Result<[u8; FX_STAGE_COUNT], String> {
    if let Some(s) = v.as_str() {
        if s.trim().eq_ignore_ascii_case("default") {
            return Ok(DEFAULT_CHANNEL_FX_ORDER);
        }
        return Err(
            "fx_order must be 'default' or an array of 5 unique stages [duck,lpf,hpf,eq,drive]"
                .into(),
        );
    }
    let arr = v.as_array().ok_or(
        "fx_order must be 'default' or an array of 5 unique stages [duck,lpf,hpf,eq,drive]",
    )?;
    if arr.len() != FX_STAGE_COUNT {
        return Err(format!(
            "fx_order must contain all {FX_STAGE_COUNT} stages (duck, lpf, hpf, eq, drive)"
        ));
    }
    let mut order = [0u8; FX_STAGE_COUNT];
    let mut seen = [false; FX_STAGE_COUNT];
    for (i, entry) in arr.iter().enumerate() {
        let name = entry
            .as_str()
            .ok_or("fx_order entries must be strings (duck|lpf|hpf|eq|drive)")?;
        let stage = parse_fx_stage(name)?;
        if seen[stage as usize] {
            return Err(format!("fx_order contains duplicate stage '{name}'"));
        }
        seen[stage as usize] = true;
        order[i] = stage;
    }
    Ok(order)
}

fn automation_param_name(p: AutomationParam) -> &'static str {
    match p {
        AutomationParam::Volume => "volume",
        AutomationParam::Pan => "pan",
        AutomationParam::Filter => "filter",
        AutomationParam::Pwm => "pwm",
        AutomationParam::Hpf => "hpf",
    }
}

fn parse_automation_param(s: &str) -> Result<AutomationParam, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "volume" | "vol" => Ok(AutomationParam::Volume),
        "pan" | "panning" => Ok(AutomationParam::Pan),
        "filter" | "lpf" | "cutoff" => Ok(AutomationParam::Filter),
        "pwm" | "pulse" | "pulse_width" => Ok(AutomationParam::Pwm),
        "hpf" | "highpass" | "high_pass" => Ok(AutomationParam::Hpf),
        other => Err(format!(
            "unknown automation param '{other}' (use volume|pan|filter|pwm|hpf)"
        )),
    }
}

fn macro_kind_name(kind: MacroTargetKind) -> &'static str {
    match kind {
        MacroTargetKind::None => "none",
        MacroTargetKind::MasterFx => "mfx",
        MacroTargetKind::SendA => "send_a",
        MacroTargetKind::SendB => "send_b",
        MacroTargetKind::ChannelFilter => "filter",
        MacroTargetKind::BusReturn => "return",
        MacroTargetKind::DuckDepth => "duck",
    }
}

fn parse_macro_kind(s: &str) -> Result<MacroTargetKind, String> {
    match s.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "none" => Ok(MacroTargetKind::None),
        "mfx" | "masterfx" | "master_fx" => Ok(MacroTargetKind::MasterFx),
        "send_a" | "senda" => Ok(MacroTargetKind::SendA),
        "send_b" | "sendb" => Ok(MacroTargetKind::SendB),
        "filter" | "channel_filter" | "chipfilter" | "ch_filter" => {
            Ok(MacroTargetKind::ChannelFilter)
        }
        "return" | "bus_return" | "busreturn" | "bus" => Ok(MacroTargetKind::BusReturn),
        "duck" | "duck_depth" | "duckdepth" => Ok(MacroTargetKind::DuckDepth),
        other => Err(format!(
            "unknown macro target kind '{other}' (use none|mfx|send_a|send_b|filter|return|duck)"
        )),
    }
}

fn macro_target_string(t: MacroTarget) -> String {
    let t = t.sanitized();
    match t.kind {
        MacroTargetKind::None => "none".to_string(),
        MacroTargetKind::MasterFx => format!("mfx:{}", t.index),
        MacroTargetKind::SendA => format!("send_a:{}", t.index),
        MacroTargetKind::SendB => format!("send_b:{}", t.index),
        MacroTargetKind::ChannelFilter => format!("filter:{}", t.index),
        MacroTargetKind::BusReturn => format!("return:{}", t.index),
        MacroTargetKind::DuckDepth => format!("duck:{}", t.index),
    }
}

fn parse_macro_target(s: &str, channels: usize) -> Result<MacroTarget, String> {
    let raw = s.trim().to_ascii_lowercase();
    if raw.is_empty() || raw == "none" {
        return Ok(MacroTarget::default());
    }
    let (kind_s, idx_s) = raw
        .split_once(':')
        .or_else(|| raw.split_once(' '))
        .ok_or_else(|| {
            format!("invalid macro target '{s}' (use e.g. mfx:11, send_a:0, return:1)")
        })?;
    let kind = parse_macro_kind(kind_s)?;
    let index = idx_s
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("invalid target index in macro target '{s}'"))?;
    if kind == MacroTargetKind::None {
        return Ok(MacroTarget::default());
    }
    let count = kind.target_count_for(channels);
    if index >= count {
        return Err(format!(
            "target index {index} out of range for {} (0..{})",
            kind.label(),
            count.saturating_sub(1)
        ));
    }
    Ok(MacroTarget { kind, index })
}

#[cfg(test)]
mod tests {
    use crate::json::Json;

    #[test]
    fn routing_tools_validate_apply_in_one_undo_and_read_back() {
        let mut s = crate::agent_api::AgentSession::from_new_song(4);
        let before = s.undo_depth();
        let res = s
            .call_tool(
                "set_routing",
                &Json::parse(
                    r#"{"channels":[{"ch":1,"send_a":40,"send_b":25,"filter":60,"duck_source":0,"duck_depth":80,"duck_release":50}],"buses":{"delay":{"enabled":true,"sync":false,"ms":220,"feedback":50,"tone":70,"return_level":90},"reverb":{"size":75,"damp":40,"predelay":20,"return_level":60}},"macros":[{"index":0,"value":50,"target":"mfx:11"},{"index":1,"value":30,"target":"send_a:2"},{"index":2,"value":100,"target":"send_b:0"}]}"#,
                )
                .unwrap(),
            )
            .unwrap();
        assert_eq!(s.undo_depth(), before + 1);
        assert_eq!(s.module.channel_send_a[1], 40);
        assert_eq!(s.module.channel_send_b[1], 25);
        assert_eq!(s.module.channel_filter[1], 60);
        assert_eq!(s.module.channel_duck[1].source, 0);
        assert_eq!(s.module.channel_duck[1].depth, 80);
        assert_eq!(s.module.channel_duck[1].release_ms, 50);
        assert!(!s.module.send_buses.delay.sync);
        assert_eq!(s.module.send_buses.delay.ms, 220);
        assert_eq!(s.module.send_buses.reverb.size, 75);
        assert_eq!(s.module.master_fx.reverb_mix, 50);
        assert_eq!(s.module.channel_send_a[2], 30, "send_a macro applies");
        assert_eq!(s.module.channel_send_b[0], 100, "send_b macro applies");
        let ch1 = res
            .get("channels")
            .and_then(Json::as_array)
            .unwrap()
            .get(1)
            .unwrap();
        assert_eq!(ch1.get("send_a").and_then(Json::as_i64), Some(40));
        assert_eq!(ch1.get("duck_source").and_then(Json::as_i64), Some(0));
        let m0 = res
            .get("macros")
            .and_then(Json::as_array)
            .unwrap()
            .first()
            .unwrap();
        assert_eq!(m0.get("target").and_then(Json::as_str), Some("mfx:11"));

        // Automation: replace the volume lane deterministically.
        let before_auto = s.undo_depth();
        s.call_tool(
            "set_automation",
            &Json::parse(
                r#"{"replace":true,"lanes":[{"ch":1,"param":"volume","points":[[64,100],[0,20]]},{"ch":1,"param":"filter","points":[{"row":0,"value":100},{"row":32,"value":30}]}]}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(s.undo_depth(), before_auto + 1);
        assert_eq!(s.module.automation.len(), 2);
        assert_eq!(s.module.automation[0].points[0].row, 0);
        assert_eq!(s.module.automation[0].points[0].value, 20);
        assert_eq!(s.module.automation[0].points[1].row, 64);
        assert_eq!(
            s.module.automation[1].param,
            crate::model::AutomationParam::Filter
        );
        let routing = s.call_tool("get_routing", &Json::obj(vec![])).unwrap();
        assert_eq!(
            routing
                .get("automation")
                .and_then(Json::as_array)
                .map(|a| a.len()),
            Some(2)
        );

        // Validation failures must not push undo or mutate the module.
        let undo_now = s.undo_depth();
        assert!(s
            .call_tool(
                "set_routing",
                &Json::parse(r#"{"channels":[{"ch":9,"send_a":50}]}"#).unwrap()
            )
            .is_err());
        assert!(s
            .call_tool(
                "set_routing",
                &Json::parse(r#"{"macros":[{"index":0,"target":"mfx:99"}]}"#).unwrap()
            )
            .is_err());
        assert!(s
            .call_tool(
                "set_automation",
                &Json::parse(r#"{"lanes":[{"ch":0,"param":"bogus","points":[[0,50]]}]}"#).unwrap()
            )
            .is_err());
        assert_eq!(s.undo_depth(), undo_now);
        assert_eq!(s.module.automation.len(), 2);

        // One undo reverts the whole automation edit.
        s.call_tool("undo", &Json::obj(vec![])).unwrap();
        assert!(s.module.automation.is_empty());
    }

    #[test]
    fn headless_mixer_state_persists_in_projects_and_resets_on_other_songs() {
        let mut s = crate::agent_api::AgentSession::from_new_song(4);
        let before = s.undo_depth();
        let res = s
            .call_tool(
                "set_mixer",
                &Json::parse(
                    r#"{"master_volume":70,"limiter_enabled":false,"limiter_ceiling_db":-3.0,"channels":[{"ch":1,"volume":140,"pan":40,"width":160,"mute":true,"solo":false}]}"#,
                )
                .unwrap(),
            )
            .unwrap();
        assert_eq!(s.undo_depth(), before + 1);
        assert_eq!(res.get("master_volume").and_then(Json::as_i64), Some(70));
        assert_eq!(
            res.get("limiter_enabled").and_then(Json::as_bool),
            Some(false)
        );
        assert!(
            res.get("limiter_ceiling_db")
                .and_then(Json::as_f64)
                .unwrap()
                < -2.9
        );
        let ch1 = res.get("channels").and_then(Json::as_array).unwrap()[1].clone();
        assert_eq!(ch1.get("volume").and_then(Json::as_i64), Some(140));
        assert_eq!(ch1.get("pan").and_then(Json::as_i64), Some(40));
        assert_eq!(ch1.get("width").and_then(Json::as_i64), Some(160));
        assert_eq!(ch1.get("mute").and_then(Json::as_bool), Some(true));
        assert_eq!(s.module.mixer.master_volume, 70);
        assert_eq!(s.module.mixer.channel_volume[1], 140);
        assert!(s.module.mixer.mute[1]);
        assert!(!s.module.mixer.limiter_enabled);
        assert_eq!(s.mix.master_volume, 70);
        assert_eq!(s.mix.channel_volume[1], 140);
        assert!(!s.limiter_enabled);

        // Project saves the mixer/limiter; loading it fills a fresh session
        // (including the analysis mixer snapshot and limiter state).
        let dir = std::env::temp_dir();
        let project = dir.join(format!(
            "loomtrak_studio_mcp_mix_{}.ltstudio",
            std::process::id()
        ));
        s.call_tool(
            "save_song",
            &Json::obj(vec![(
                "path",
                Json::str(project.to_string_lossy().to_string()),
            )]),
        )
        .unwrap();
        let mut t = crate::agent_api::AgentSession::from_new_song(2);
        t.call_tool(
            "load_song",
            &Json::obj(vec![(
                "path",
                Json::str(project.to_string_lossy().to_string()),
            )]),
        )
        .unwrap();
        assert_eq!(t.module.mixer.master_volume, 70);
        assert_eq!(t.module.mixer.channel_volume[1], 140);
        assert_eq!(t.module.mixer.channel_pan[1], 40);
        assert_eq!(t.module.mixer.channel_width[1], 160);
        assert!(t.module.mixer.mute[1]);
        assert!(!t.module.mixer.limiter_enabled);
        assert_eq!(
            t.mix,
            crate::engine::MixSnapshot::from_mixer_state(&t.module.mixer)
        );
        assert!(!t.limiter_enabled);
        let state = t.call_tool("get_mixer_state", &Json::obj(vec![])).unwrap();
        assert_eq!(state.get("master_volume").and_then(Json::as_i64), Some(70));
        assert_eq!(
            state.get("limiter_enabled").and_then(Json::as_bool),
            Some(false)
        );

        // Loading a plain XM (no MIXS) resets the session's mixer/limiter.
        let xm = dir.join(format!("loomtrak_studio_mcp_mix_{}.xm", std::process::id()));
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/demo.xm"),
            &xm,
        )
        .unwrap();
        t.call_tool(
            "load_song",
            &Json::obj(vec![("path", Json::str(xm.to_string_lossy().to_string()))]),
        )
        .unwrap();
        assert!(t.module.mixer.is_default());
        assert!(t.mix.is_neutral());
        assert!(t.limiter_enabled);
        let _ = std::fs::remove_file(&project);
        let _ = std::fs::remove_file(&xm);

        // Undo restores the previous stored mixer in a headless session.
        let mut u = crate::agent_api::AgentSession::from_new_song(2);
        u.call_tool(
            "set_mixer",
            &Json::parse(r#"{"master_volume":60}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(u.module.mixer.master_volume, 60);
        u.call_tool("undo", &Json::obj(vec![])).unwrap();
        assert_eq!(u.module.mixer.master_volume, 100);
        assert_eq!(u.mix.master_volume, 100);

        // Invalid channels fail without pushing undo or changing the mixer, and
        // live-only controls are reported clearly in headless mode.
        let undo_now = u.undo_depth();
        assert!(u
            .call_tool(
                "set_mixer",
                &Json::parse(r#"{"channels":[{"ch":9,"volume":50}]}"#).unwrap()
            )
            .is_err());
        assert_eq!(u.undo_depth(), undo_now);
        assert!(u
            .call_tool("set_mixer", &Json::parse(r#"{"swing":60}"#).unwrap())
            .is_err());
        assert!(u.module.mixer.is_default());
    }

    #[test]
    fn set_routing_supports_hpf_drive_and_relative_automation() {
        let mut s = crate::agent_api::AgentSession::from_new_song(4);
        s.module.patterns[0].rows = 32;
        s.module.patterns.push(crate::model::Pattern::new(64, 4));
        s.module.orders = vec![0, 1];
        s.call_tool(
            "set_routing",
            &Json::parse(
                r#"{"channels":[{"ch":1,"hpf":45,"drive":60,"eq_low":-3,"eq_mid":-2,"eq_high":5}]}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(s.module.channel_hpf[1], 45);
        assert_eq!(s.module.channel_drive[1], 60);
        assert_eq!(s.module.channel_eq_low[1], -3);
        assert_eq!(s.module.channel_eq_mid[1], -2);
        assert_eq!(s.module.channel_eq_high[1], 5);
        let r = s.call_tool("get_routing", &Json::obj(vec![])).unwrap();
        let ch1 = &r.get("channels").and_then(Json::as_array).unwrap()[1];
        assert_eq!(ch1.get("hpf").and_then(Json::as_i64), Some(45));
        assert_eq!(ch1.get("drive").and_then(Json::as_i64), Some(60));
        assert_eq!(ch1.get("eq_low").and_then(Json::as_i64), Some(-3));
        assert_eq!(ch1.get("eq_mid").and_then(Json::as_i64), Some(-2));
        assert_eq!(ch1.get("eq_high").and_then(Json::as_i64), Some(5));

        s.call_tool(
            "set_automation",
            &Json::parse(
                r#"{"lanes":[{"ch":1,"param":"filter","points":[{"order":0,"row":0,"value":20},{"order":1,"row":16,"value":100}]},{"ch":1,"param":"hpf","points":[{"order":0,"row":0,"value":70},{"order":1,"row":0,"value":0}]}]}"#,
            )
            .unwrap(),
        )
        .unwrap();
        let pts = &s.module.automation[0].points;
        assert_eq!(pts[0].row, 0);
        assert_eq!(pts[1].row, 48); // 32 rows in order 0 + 16
        assert_eq!(pts[1].value, 100);
        assert_eq!(
            s.module.automation[1].param,
            crate::model::AutomationParam::Hpf
        );
        assert_eq!(s.module.automation[1].points[0].value, 70);
    }

    #[test]
    fn set_routing_supports_fx_order_and_automation_curves() {
        use crate::model::{
            DEFAULT_CHANNEL_FX_ORDER, FX_STAGE_DRIVE, FX_STAGE_DUCK, FX_STAGE_EQ, FX_STAGE_HPF,
            FX_STAGE_LPF,
        };
        let mut s = crate::agent_api::AgentSession::from_new_song(4);
        s.module.patterns[0].rows = 32;
        s.module.patterns.push(crate::model::Pattern::new(64, 4));
        s.module.orders = vec![0, 1];

        let before = s.undo_depth();
        s.call_tool(
            "set_routing",
            &Json::parse(r#"{"channels":[{"ch":1,"fx_order":["drive","eq","hpf","lpf","duck"]}]}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(s.undo_depth(), before + 1);
        assert_eq!(
            s.module.channel_fx_order[1],
            [
                FX_STAGE_DRIVE,
                FX_STAGE_EQ,
                FX_STAGE_HPF,
                FX_STAGE_LPF,
                FX_STAGE_DUCK
            ]
        );
        let r = s.call_tool("get_routing", &Json::obj(vec![])).unwrap();
        let fx: Vec<&str> = r.get("channels").and_then(Json::as_array).unwrap()[1]
            .get("fx_order")
            .and_then(Json::as_array)
            .unwrap()
            .iter()
            .filter_map(Json::as_str)
            .collect();
        assert_eq!(fx, vec!["drive", "eq", "hpf", "lpf", "duck"]);

        // Reset via "default".
        s.call_tool(
            "set_routing",
            &Json::parse(r#"{"channels":[{"ch":1,"fx_order":"default"}]}"#).unwrap(),
        )
        .unwrap();
        assert_eq!(s.module.channel_fx_order[1], DEFAULT_CHANNEL_FX_ORDER);

        // Invalid fx_order permutations fail without pushing undo.
        let undo_now = s.undo_depth();
        assert!(s
            .call_tool(
                "set_routing",
                &Json::parse(r#"{"channels":[{"ch":1,"fx_order":["drive","eq"]}]}"#).unwrap(),
            )
            .is_err());
        assert!(s
            .call_tool(
                "set_routing",
                &Json::parse(
                    r#"{"channels":[{"ch":1,"fx_order":["drive","drive","hpf","lpf","duck"]}]}"#,
                )
                .unwrap(),
            )
            .is_err());
        assert!(s
            .call_tool(
                "set_routing",
                &Json::parse(
                    r#"{"channels":[{"ch":1,"fx_order":["drive","eq","hpf","lpf","reverb"]}]}"#,
                )
                .unwrap(),
            )
            .is_err());
        assert_eq!(s.undo_depth(), undo_now);

        // Automation curves via tuple, {row,value,curve}, and {order,row,value,curve}.
        s.call_tool(
            "set_automation",
            &Json::parse(
                r#"{"lanes":[{"ch":0,"param":"filter","points":[[0,10,60],[16,80]]},{"ch":1,"param":"volume","points":[{"row":0,"value":0,"curve":-45},{"order":1,"row":8,"value":100}]}]}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(s.module.automation[0].points[0].curve, 60);
        assert_eq!(s.module.automation[0].points[1].curve, 0);
        assert_eq!(s.module.automation[1].points[0].curve, -45);
        assert_eq!(s.module.automation[1].points[1].row, 40);
        let r = s.call_tool("get_routing", &Json::obj(vec![])).unwrap();
        let lane0_pt0 = &r.get("automation").and_then(Json::as_array).unwrap()[0]
            .get("points")
            .and_then(Json::as_array)
            .unwrap()[0];
        assert_eq!(lane0_pt0.get("curve").and_then(Json::as_i64), Some(60));

        // Out-of-range curve rejects without pushing undo.
        let undo_now = s.undo_depth();
        assert!(s
            .call_tool(
                "set_automation",
                &Json::parse(r#"{"lanes":[{"ch":0,"param":"filter","points":[[0,50,150]]}]}"#)
                    .unwrap(),
            )
            .is_err());
        assert_eq!(s.undo_depth(), undo_now);
    }

    #[test]
    fn set_mixer_accepts_vol_pct_and_gain_db_aliases() {
        let mut s = crate::agent_api::AgentSession::from_new_song(4);
        s.call_tool(
            "set_mixer",
            &Json::parse(r#"{"channels":[{"ch":0,"vol_pct":75},{"ch":1,"gain_db":-6.0}]}"#)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(s.module.mixer.channel_volume[0], 75);
        assert_eq!(s.module.mixer.channel_volume[1], 50);
    }
}
