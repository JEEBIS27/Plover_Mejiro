use crate::{Error, Key, Request, Result, State, Text, Translation};

pub const MAX_STROKE_DELAY: u8 = 7;
const CAPACITY: usize = MAX_STROKE_DELAY as usize + 1;
const STROKE_CAPACITY: usize = 48;
type RawStroke = Text<STROKE_CAPACITY>;

/// How a successful translation interacts with pending text strokes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum DelayDisposition {
    Text,
    Undo,
    Enter,
    Control,
    Empty,
}

pub fn delay_disposition(raw: &str, before: State, translation: &Translation) -> DelayDisposition {
    if translation.request == Request::Undo {
        return DelayDisposition::Undo;
    }
    let output = &translation.output;
    if raw == "-n" && output.operations().iter().any(|op| op.key == Key::Return) {
        return DelayDisposition::Enter;
    }
    if translation.request != Request::Output
        || translation.next.input_mode != before.input_mode
        || output.operations().iter().any(|op| op.key != Key::Shift0)
    {
        return DelayDisposition::Control;
    }
    if output.is_empty() && translation.next == before {
        return DelayDisposition::Empty;
    }
    DelayDisposition::Text
}

/// A short FIFO for host-specific input objects. Setting depth to zero
/// disables buffering. Push returns the item that can be sent now.
#[derive(Clone)]
pub struct DelayQueue<T> {
    items: [Option<T>; MAX_STROKE_DELAY as usize],
    len: usize,
    depth: u8,
}

impl<T> Default for DelayQueue<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> DelayQueue<T> {
    pub const fn new() -> Self {
        Self {
            items: [const { None }; MAX_STROKE_DELAY as usize],
            len: 0,
            depth: 0,
        }
    }

    pub fn depth(&self) -> u8 {
        self.depth
    }

    pub fn set_depth(&mut self, depth: u8) -> Result<()> {
        if depth > MAX_STROKE_DELAY {
            return Err(Error::InvalidState);
        }
        if self.depth != depth {
            self.clear();
            self.depth = depth;
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn is_full(&self) -> bool {
        self.len == usize::from(self.depth)
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &T> {
        self.items[..self.len]
            .iter()
            .map(|item| item.as_ref().unwrap())
    }

    pub fn clear(&mut self) {
        for item in &mut self.items[..self.len] {
            *item = None;
        }
        self.len = 0;
    }

    pub fn pop_back(&mut self) -> Option<T> {
        if self.is_empty() {
            return None;
        }
        self.len -= 1;
        self.items[self.len].take()
    }

    pub fn pop_front(&mut self) -> Option<T> {
        if self.is_empty() {
            return None;
        }
        self.items[..self.len].rotate_left(1);
        self.pop_back()
    }

    pub fn push(&mut self, item: T) -> Option<T> {
        if self.depth == 0 {
            return Some(item);
        }
        let ready = if self.is_full() {
            self.pop_front()
        } else {
            None
        };
        self.items[self.len] = Some(item);
        self.len += 1;
        ready
    }
}

/// A batch to send in order, with one host receipt per stroke.
#[derive(Clone, Copy)]
pub struct DelayedStrokes {
    strokes: [RawStroke; CAPACITY],
    len: usize,
    flushed_by_enter: bool,
}

impl DelayedStrokes {
    const fn new() -> Self {
        Self {
            strokes: [Text::new(); CAPACITY],
            len: 0,
            flushed_by_enter: false,
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = &str> {
        self.strokes[..self.len].iter().map(Text::as_str)
    }

    /// Enter released pending input without sending a host key.
    pub fn flushed_by_enter(&self) -> bool {
        self.flushed_by_enter
    }

    fn push(&mut self, raw: RawStroke) {
        self.strokes[self.len] = raw;
        self.len += 1;
    }
}

/// Withholds recent strokes before they reach the host's confirmed session.
/// Inspect pending strokes against a copy of that session's linguistic state.
/// Apply a returned batch through the normal host input and undo path.
#[derive(Clone)]
pub struct StrokeDelay {
    queue: DelayQueue<RawStroke>,
}

impl Default for StrokeDelay {
    fn default() -> Self {
        Self::new()
    }
}

impl StrokeDelay {
    pub const fn new() -> Self {
        Self {
            queue: DelayQueue::new(),
        }
    }

    pub fn depth(&self) -> u8 {
        self.queue.depth()
    }

    /// Changing depth discards pending strokes. Keep the confirmed session.
    pub fn set_depth(&mut self, depth: u8) -> Result<()> {
        self.queue.set_depth(depth)
    }

    pub fn pending(&self) -> impl ExactSizeIterator<Item = &str> {
        self.queue.iter().map(Text::as_str)
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    pub fn cancel_last(&mut self) -> bool {
        self.queue.pop_back().is_some()
    }

    pub fn flush(&mut self) -> DelayedStrokes {
        let mut ready = DelayedStrokes::new();
        while let Some(stroke) = self.queue.pop_front() {
            ready.push(stroke);
        }
        ready
    }

    /// Classify against the state after all pending strokes. Text normally
    /// advances the FIFO. Undo cancels pending text, Return flushes it, and
    /// other operations flush before executing to preserve input order.
    pub fn accept(
        &mut self,
        raw: &str,
        mut state: State,
        mut translate: impl FnMut(&str, State) -> Result<Translation>,
    ) -> Result<DelayedStrokes> {
        let stroke = RawStroke::of(raw)?;
        let mut ready = DelayedStrokes::new();
        if self.depth() == 0 {
            ready.push(stroke);
            return Ok(ready);
        }

        for pending in self.pending() {
            state = translate(pending, state)?.next;
        }
        match delay_disposition(raw, state, &translate(raw, state)?) {
            DelayDisposition::Undo if self.cancel_last() => {}
            DelayDisposition::Enter if !self.queue.is_empty() => {
                ready = self.flush();
                ready.flushed_by_enter = true;
            }
            DelayDisposition::Text => {
                if let Some(sent) = self.queue.push(stroke) {
                    ready.push(sent);
                }
            }
            DelayDisposition::Empty => {}
            _ => {
                ready = self.flush();
                ready.push(stroke);
            }
        }
        Ok(ready)
    }
}
