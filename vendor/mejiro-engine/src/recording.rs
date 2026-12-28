//! Compatibility with firmware built against the original recording interface.
//! No session stores keyboard input or produces replay events.
use crate::{Error, MACRO_KEYS, Output, Result, Session};

pub const EXTERNAL_CAPACITY: usize = 128;

/// HID usage page 7 (keyboard), 12 (consumer), or 1 (system control).
/// Kind 0 changes modifiers only; 1 presses a usage; 2 releases it.
/// Modifiers use the standard eight HID bits. This records output, not timing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct HidEvent {
    pub usage: u16,
    pub page: u8,
    pub mods: u8,
    pub kind: u8,
    pub reserved: u8,
}
impl HidEvent {
    pub fn valid(self) -> bool {
        self.reserved == 0
            && match self.kind {
                0 => self.page == 7 && self.usage == 0,
                1 | 2 => {
                    matches!(self.page, 1 | 7 | 12)
                        && self.usage != 0
                        && (self.page != 7 || self.usage < 256)
                }
                _ => false,
            }
    }
}

/// Execute after `operation_index` semantic key actions and `byte_offset` text
/// bytes of the corresponding Output. Offsets always refer to UTF-8 boundaries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct RecordedEvent {
    pub byte_offset: u16,
    pub operation_index: u8,
    pub reserved: u8,
    pub event: HidEvent,
}

impl<const H: usize> Session<H> {
    pub fn recording(&self, index: usize) -> Option<bool> {
        MACRO_KEYS.get(index).map(|_| false)
    }
    pub fn recorded(&self, index: usize) -> Option<&Output> {
        static EMPTY: Output = Output::new();
        MACRO_KEYS.get(index).map(|_| &EMPTY)
    }
    pub fn recorded_external(&self, index: usize) -> Option<&[RecordedEvent]> {
        MACRO_KEYS.get(index).map(|_| &[][..])
    }
    pub fn replayed_external(&self) -> &[RecordedEvent] {
        &[]
    }
    /// Validate host events as before, without retaining them.
    pub fn record_external(&mut self, events: &[HidEvent]) -> Result<()> {
        if events.iter().any(|e| !e.valid()) {
            return Err(Error::InvalidState);
        }
        Ok(())
    }
    pub fn abort_recordings(&mut self) {}
}
