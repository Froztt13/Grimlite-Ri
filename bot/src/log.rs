//! Thread-safe log buffers for Debug, Script, and Chat messages.

use chrono::Local;
use parking_lot::Mutex;
use std::collections::VecDeque;

const MAX_LINES: usize = 500;

#[derive(Default)]
pub struct LogBuffer {
    debug: Mutex<VecDeque<String>>,
    script: Mutex<VecDeque<String>>,
    chat: Mutex<VecDeque<String>>,
}

impl LogBuffer {
    fn push_line(target: &Mutex<VecDeque<String>>, message: &str) {
        let line = format!("[{}] {}", Local::now().format("%H:%M:%S"), message);
        let mut buf = target.lock();
        if buf.len() >= MAX_LINES {
            buf.pop_front();
        }
        buf.push_back(line);
    }

    pub fn push_debug(&self, message: impl AsRef<str>) {
        Self::push_line(&self.debug, message.as_ref());
    }

    pub fn push_script(&self, message: impl AsRef<str>) {
        Self::push_line(&self.script, message.as_ref());
    }

    pub fn push_chat(&self, message: impl AsRef<str>) {
        Self::push_line(&self.chat, message.as_ref());
    }

    pub fn debug_lines(&self) -> Vec<String> {
        self.debug.lock().iter().cloned().collect()
    }

    pub fn script_lines(&self) -> Vec<String> {
        self.script.lock().iter().cloned().collect()
    }

    pub fn chat_lines(&self) -> Vec<String> {
        self.chat.lock().iter().cloned().collect()
    }

    pub fn clear_debug(&self) {
        self.debug.lock().clear();
    }

    pub fn clear_script(&self) {
        self.script.lock().clear();
    }

    pub fn clear_chat(&self) {
        self.chat.lock().clear();
    }
}
