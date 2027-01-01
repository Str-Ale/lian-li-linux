use super::runtime::{ActiveTarget, LcdBackend};
use super::ServiceManager;
use crate::ipc::lcd::{hs2_retry_busy, hs2_retry_unavailable};
use anyhow::{Context, Result};
use lianli_devices::winusb::lcd::{LcdLink, WinUsbLcdDevice};
use lianli_shared::screen::ScreenInfo;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use tracing::warn;

#[derive(Default)]
pub(super) struct DisplayRecovery {
    // A disappearing sibling must not shift a legacy index onto a different panel.
    bindings: HashMap<usize, String>,
    opening: HashMap<String, Opening<WinUsbLcdDevice>>,
    retiring: HashMap<String, Retirement>,
    turn_off: Arc<AtomicBool>,
}

struct Opening<T> {
    address: u8,
    cancelled: Arc<AtomicBool>,
    worker: JoinHandle<Result<T>>,
}

impl<T: Send + 'static> Opening<T> {
    fn spawn(
        address: u8,
        open: impl FnOnce(&AtomicBool) -> Result<T> + Send + 'static,
    ) -> Result<Self> {
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancelled);
        let worker = thread::Builder::new()
            .name("lcd-open".into())
            .spawn(move || open(&stop))
            .context("Starting display open worker")?;
        Ok(Self {
            address,
            cancelled,
            worker,
        })
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    fn finish(self, address: u8) -> Option<Result<T>> {
        let result = self.worker.join();
        if self.cancelled.load(Ordering::Acquire) || address != self.address {
            return None;
        }
        Some(result.unwrap_or_else(|_| Err(anyhow::anyhow!("Display open worker panicked"))))
    }
}

struct Retirement {
    worker: Option<JoinHandle<()>>,
    // Timed-out senders and retiring overlays can outlive the target.
    transport: Weak<LcdLink>,
}

impl DisplayRecovery {
    pub fn clear_bindings(&mut self) {
        self.bindings.clear();
    }

    pub fn retain_bindings(&mut self, selections: &[lianli_shared::config::LcdConfig]) {
        self.bindings.retain(|index, _| {
            selections
                .iter()
                .any(|cfg| cfg.serial.is_none() && cfg.index == Some(*index))
        });
    }

    pub fn resolve_index<T>(
        &mut self,
        index: usize,
        candidates: &[T],
        id: impl Fn(&T) -> &str,
    ) -> Option<usize> {
        if let Some(bound) = self.bindings.get(&index) {
            return candidates
                .iter()
                .position(|candidate| id(candidate) == bound);
        }
        let selected = id(candidates.get(index)?);
        if self.bindings.values().any(|value| value == selected) {
            return None;
        }
        self.bindings.insert(index, selected.to_owned());
        Some(index)
    }

    pub fn any_busy(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.opening
            .keys()
            .chain(self.retiring.keys())
            .any(|id| matches(id))
    }

    pub fn busy(&self, id: &str) -> bool {
        self.retiring.contains_key(id) || self.opening.contains_key(id)
    }

    pub fn retire(&mut self, mut target: ActiveTarget) {
        let LcdBackend::WinUsb(sender) = &target.lcd else {
            return;
        };
        if target.isolated_address.is_none() {
            return;
        }
        let id = target.device_identity.clone();
        let transport = sender
            .shared_transport()
            .map(|link| Arc::downgrade(&link))
            .unwrap_or_default();
        target.request_removal();
        let turn_off = Arc::clone(&self.turn_off);
        let worker = thread::Builder::new()
            .name("lcd-retire".into())
            .spawn(move || {
                target.stop();
                if turn_off.load(Ordering::Acquire) {
                    if let Err(error) = target.shutdown(
                        None,
                        &mut lianli_devices::crypto::PacketBuilder::new(),
                        true,
                    ) {
                        warn!("Could not turn off retiring LCD: {error:#}");
                    }
                }
            })
            .map_err(|error| warn!("Could not start LCD retirement worker: {error}"))
            .ok();
        self.retiring.insert(id, Retirement { worker, transport });
    }

    pub fn poll_open(
        &mut self,
        id: &str,
        address: u8,
        open: impl FnOnce(&AtomicBool) -> Result<WinUsbLcdDevice> + Send + 'static,
    ) -> Option<Result<WinUsbLcdDevice>> {
        if self.retiring.contains_key(id) || lianli_transport::usb::shutting_down() {
            return None;
        }
        if let Some(job) = self.opening.get(id) {
            if job.address != address {
                job.cancel();
            }
            if !job.worker.is_finished() {
                return None;
            }
            return self.opening.remove(id)?.finish(address);
        }
        match Opening::spawn(address, open) {
            Ok(job) => {
                self.opening.insert(id.to_owned(), job);
                None
            }
            Err(error) => Some(Err(error)),
        }
    }

    pub fn finish_scan(&mut self, wanted: &HashSet<String>) {
        self.retiring.retain(|_, retirement| {
            if retirement
                .worker
                .as_ref()
                .is_some_and(|task| !task.is_finished())
            {
                return true;
            }
            if retirement
                .worker
                .take()
                .is_some_and(|task| task.join().is_err())
            {
                warn!("LCD retirement worker panicked");
            }
            retirement.transport.strong_count() != 0
        });
        let cancelled: Vec<_> = self
            .opening
            .extract_if(|id, job| {
                if wanted.contains(id) {
                    return false;
                }
                job.cancel();
                job.worker.is_finished()
            })
            .collect();
        for (_, job) in cancelled {
            if job.worker.join().is_err() {
                warn!("Cancelled LCD open worker panicked");
            }
        }
    }

    pub fn stop(&mut self, turn_off: bool) {
        self.turn_off.store(turn_off, Ordering::Release);
        for job in self.opening.values() {
            job.cancel();
        }
        for (_, job) in self.opening.drain() {
            if let Ok(Ok(mut lcd)) = job.worker.join() {
                if turn_off {
                    let result =
                        lianli_transport::usb::with_teardown_io(Duration::from_secs(3), || {
                            lcd.stop_playback()?;
                            lcd.set_brightness_val(0)
                        });
                    if let Err(error) = result {
                        warn!("Could not turn off newly opened LCD: {error:#}");
                    }
                }
            }
        }
        for (_, retirement) in self.retiring.drain() {
            if let Some(worker) = retirement.worker {
                let _ = worker.join();
            }
        }
    }
}

impl Drop for DisplayRecovery {
    fn drop(&mut self) {
        self.stop(false);
    }
}

impl ServiceManager {
    pub(super) fn retry_waiting_displays(&mut self) {
        let now = Instant::now();
        for recovery in self.lcd_transfer_recovery.values_mut() {
            recovery.retry_if_waiting(now);
        }
        for target in self.targets.lock().values_mut() {
            target.retry_if_waiting(now);
        }
    }

    pub(super) fn retry_hs2_display(&mut self, id: &str) -> Result<()> {
        if self.display_recovery.busy(id)
            || self.startup_image_job.is_some()
            || self.startup_image_quarantine.contains(id)
            || self.lcd_group_recovery.blocks(id)
            || self.mode_switch_suppressed(id)
            || self.pixel_clean_preparation.is_some()
            || !self.pixel_clean_sessions.is_empty()
            || lianli_transport::usb::shutting_down()
        {
            return Err(hs2_retry_busy());
        }
        let mut matches = self.media_targets.iter().filter(|(_, target)| {
            target.device_id == id && target.screen == ScreenInfo::HYDROSHIFT2_OLED_CURVE
        });
        let (&index, selected) = matches.next().ok_or_else(hs2_retry_unavailable)?;
        let saved = self.config.as_ref().and_then(|cfg| cfg.lcds.get(index));
        if matches.next().is_some()
            || saved.is_none_or(|cfg| super::media::selection_key(cfg) != selected.selection)
            || self.media_asset_targets.get(&index) != Some(selected)
        {
            return Err(hs2_retry_unavailable());
        }
        let asset = self
            .media_assets
            .get(&index)
            .ok_or_else(hs2_retry_unavailable)?;
        if self.media_requested_keys.get(index) != Some(&asset.config_key) {
            return Err(if self.media_preparation.is_busy() {
                hs2_retry_busy()
            } else {
                hs2_retry_unavailable()
            });
        }
        let mut targets = self
            .targets
            .try_lock_for(Duration::from_millis(10))
            .ok_or_else(hs2_retry_busy)?;
        if let Some(target) = targets.get_mut(&index) {
            if target.device_identity != id
                || !matches!(&target.lcd, LcdBackend::WinUsb(sender) if sender.is_hs2_oled_curve())
            {
                return Err(hs2_retry_unavailable());
            }
            target.request_removal().ok_or_else(hs2_retry_busy)?;
            let target = targets.remove(&index).ok_or_else(hs2_retry_unavailable)?;
            drop(targets);
            self.lcd_transfer_recovery.remove(id);
            self.display_recovery.retire(target);
            return Ok(());
        }
        if self
            .lcd_transfer_recovery
            .get_mut(id)
            .is_some_and(|retry| retry.retry_now(Instant::now()))
        {
            return Ok(());
        }
        Err(hs2_retry_unavailable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_assignments_survive_partial_disconnect_and_out_of_order_return() {
        let mut display = DisplayRecovery::default();
        let first = ["curve", "flex-a", "flex-b", "flex-c"];
        for index in 0..4 {
            assert_eq!(display.resolve_index(index, &first, |id| *id), Some(index));
        }
        let partial = ["flex-a", "flex-c"];
        assert_eq!(display.resolve_index(0, &partial, |id| *id), None);
        assert_eq!(display.resolve_index(1, &partial, |id| *id), Some(0));
        assert_eq!(display.resolve_index(2, &partial, |id| *id), None);
        assert_eq!(display.resolve_index(3, &partial, |id| *id), Some(1));
        let returned = ["flex-b", "flex-c", "flex-a", "curve"];
        for (index, expected) in first.iter().enumerate() {
            let selected = display.resolve_index(index, &returned, |id| *id).unwrap();
            assert_eq!(returned[selected], *expected);
        }
    }

    #[test]
    fn cancelled_or_replaced_panel_cannot_publish_a_late_open() {
        let old = Opening::spawn(12, |_| Ok(1)).unwrap();
        assert!(old.finish(17).is_none());
        let cancelled = Opening::spawn(17, |_| Ok(2)).unwrap();
        cancelled.cancel();
        assert!(cancelled.finish(17).is_none());
        let current = Opening::spawn(17, |_| Ok(3)).unwrap();
        assert_eq!(current.finish(17).unwrap().unwrap(), 3);
    }
}
