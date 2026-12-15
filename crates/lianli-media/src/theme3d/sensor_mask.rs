use super::{
    bar_fraction, format_value, unit_key, MediaError, SensorLookup, CANVAS_HEIGHT, CANVAS_WIDTH,
};
use crate::common::get_exact_text_metrics;
use crate::custom::helpers::fill_rounded_rect;
use crate::text_raster::draw_text_mut;
use crate::text_work::FrameTextWork;
use ab_glyph::FontVec;
use image::{imageops, Rgba, RgbaImage};
use lianli_shared::theme3d::{metric_unit, Theme3dSensorMask, Theme3dSlotConfig};
use std::path::PathBuf;

const INSET: u32 = 48;
const CELL: u32 = 352;
const HEIGHT: u32 = 192;
const TRACK: u32 = CELL - 56;
const ACCENT: Rgba<u8> = Rgba([101, 225, 255, 255]);
const WHITE: Rgba<u8> = Rgba([250, 253, 255, 255]);

pub(super) struct SensorMask {
    left: i64,
    top: i64,
    strip: RgbaImage,
    font: FontVec,
    slots: Vec<Theme3dSlotConfig>,
}

impl SensorMask {
    pub(super) fn load(
        config: &Theme3dSensorMask,
        font_path: impl FnOnce() -> Option<PathBuf>,
    ) -> Option<Self> {
        if !config.is_valid() {
            return None;
        }
        let font = crate::fonts::load(&font_path()?).ok()?;
        let work = FrameTextWork::begin();
        let width = CELL * config.slots.len() as u32;
        let mut strip = RgbaImage::new(width, HEIGHT);
        fill_rounded_rect(
            &mut strip,
            0,
            0,
            width,
            HEIGHT,
            32.0,
            Rgba([9, 16, 29, 205]),
        );
        for (i, slot) in config.slots.iter().enumerate() {
            let x = i as i32 * CELL as i32;
            if i != 0 {
                fill_rounded_rect(
                    &mut strip,
                    x - 1,
                    28,
                    2,
                    136,
                    0.0,
                    Rgba([162, 201, 230, 90]),
                );
            }
            let label = short_label(slot.metric.as_deref()?);
            let (w, h, dx, dy, _) = get_exact_text_metrics(&font, label, 44.0.into());
            draw_text_mut(
                &mut strip,
                Rgba([183, 212, 236, 255]),
                x + (CELL as i32 - w) / 2 - dx,
                41 - h / 2 - dy,
                44.0,
                &font,
                label,
            );
            fill_rounded_rect(
                &mut strip,
                x + 28,
                162,
                TRACK,
                6,
                3.0,
                Rgba([55, 79, 99, 210]),
            );
        }
        work.check().ok()?;
        let offset =
            |free: u32, percent: u8| INSET + ((free - 2 * INSET) * u32::from(percent) + 50) / 100;
        Some(Self {
            left: i64::from(offset(CANVAS_HEIGHT - width, config.x)),
            top: i64::from(offset(CANVAS_WIDTH - HEIGHT, config.y)),
            strip,
            font,
            slots: config.slots.clone(),
        })
    }

    pub(super) fn metrics(&self) -> impl Iterator<Item = &str> {
        self.slots.iter().filter_map(|slot| slot.metric.as_deref())
    }

    pub(super) fn lookups(&self) -> impl Iterator<Item = Option<SensorLookup>> + '_ {
        self.slots
            .iter()
            .map(|slot| SensorLookup::for_slot(Some(slot), slot.metric.as_deref()?))
    }

    pub(super) fn draw(
        &self,
        canvas: &mut RgbaImage,
        values: &[Option<f32>],
    ) -> Result<(), MediaError> {
        let work = FrameTextWork::begin();
        let mut strip = self.strip.clone();
        for (i, slot) in self.slots.iter().enumerate() {
            let Some(unit) = slot.metric.as_deref().and_then(metric_unit) else {
                continue;
            };
            let x = i as i32 * CELL as i32;
            let value = values.get(i).copied().flatten().filter(|v| v.is_finite());
            let reading = value.and_then(|v| format_value(unit, v));
            let text = reading.as_ref().map_or("--", |v| v.text.as_str());
            let key = reading.as_ref().map_or(unit_key(unit), |v| v.unit_key);
            self.draw_reading(&mut strip, x, text, unit_label(key));
            if let Some(v) = value {
                let fraction = bar_fraction(unit, slot.bar_max, v).clamp(0.0, 1.0);
                let width = (TRACK as f32 * fraction).round() as u32;
                fill_rounded_rect(&mut strip, x + 28, 162, width, 6, 3.0, ACCENT);
            }
        }
        work.check()?;
        // The placement controls are landscape. The panel takes clockwise portrait pixels.
        let x = i64::from(CANVAS_WIDTH - HEIGHT) - self.top;
        imageops::replace(canvas, &imageops::rotate90(&strip), x, self.left);
        Ok(())
    }

    fn draw_reading(&self, strip: &mut RgbaImage, x: i32, text: &str, unit: &str) {
        let (uw, uh, ux, uy, _) = get_exact_text_metrics(&self.font, unit, 46.0.into());
        let available = TRACK as i32 - uw - 14;
        let mut size = 98.0;
        let mut metrics = get_exact_text_metrics(&self.font, text, size.into());
        if metrics.0 > available {
            size *= available as f32 / metrics.0 as f32;
            metrics = get_exact_text_metrics(&self.font, text, size.into());
        }
        let (w, h, dx, dy, _) = metrics;
        let left = x + (CELL as i32 - w - 14 - uw) / 2;
        draw_text_mut(
            strip,
            WHITE,
            left - dx,
            106 - h / 2 - dy,
            size,
            &self.font,
            text,
        );
        draw_text_mut(
            strip,
            ACCENT,
            left + w + 14 - ux,
            118 - uh / 2 - uy,
            46.0,
            &self.font,
            unit,
        );
    }
}

fn short_label(metric: &str) -> &str {
    match metric {
        "CPULOAD" => "CPU LOAD",
        "GPULOAD" => "GPU LOAD",
        "RAMLOAD" => "RAM LOAD",
        "DRVLOAD" => "DRIVE",
        "CPUTEMP" => "CPU TEMP",
        "GPUTEMP" => "GPU TEMP",
        "HDDTEMP" => "HDD TEMP",
        "CPUFAN" => "CPU FAN",
        "GPUFAN" => "GPU FAN",
        "PUMPLIANLI" => "PUMP",
        "CPUPWR" => "CPU PWR",
        "GPUPWR" => "GPU PWR",
        "CPUVOLTAGE" => "CPU VOLT",
        "GPUVOLTAGE" => "GPU VOLT",
        "CPUCLOCK_G" => "CPU CLK",
        "GPUCLOCK_G" => "GPU CLK",
        "RAM_GB" => "RAM",
        "UPSPEED" => "UP",
        "DOWNDSPEED" => "DOWN",
        _ => metric,
    }
}

fn unit_label(key: &str) -> &str {
    match key {
        "PERCENT" => "%",
        "C" => "°C",
        "GHZ" => "GHz",
        "KB-S" => "KB/s",
        "MB-S" => "MB/s",
        _ => key,
    }
}
