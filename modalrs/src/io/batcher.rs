/// Batches input data to reduce RPC overhead.
///
/// Collects bytes until either the threshold is reached (immediate flush)
/// or a timer expires (delayed flush). Used by both CLI shell and WebSocket
/// shell to batch stdin writes.
pub struct InputBatcher {
    max_bytes: usize,
    buffer: Vec<u8>,
}

impl InputBatcher {
    /// Create a new batcher with the given threshold.
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes: max_bytes.max(1),
            buffer: Vec::new(),
        }
    }

    /// Push data into the buffer. Returns true if threshold reached and should flush.
    pub fn push(&mut self, data: &[u8]) -> bool {
        self.buffer.extend_from_slice(data);
        self.buffer.len() >= self.max_bytes
    }

    /// Take all buffered data, leaving buffer empty.
    pub fn take(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.buffer)
    }

    /// Check if buffer is empty.
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::InputBatcher;

    #[test]
    fn flushes_on_threshold() {
        let mut batcher = InputBatcher::new(4);
        assert!(!batcher.push(b"ab"));
        assert!(batcher.push(b"cd"));
        assert_eq!(batcher.take(), b"abcd");
        assert!(batcher.is_empty());
    }

    #[test]
    fn preserves_order() {
        let mut batcher = InputBatcher::new(8);
        assert!(!batcher.push(b"hello"));
        assert!(batcher.push(b"world"));
        assert_eq!(batcher.take(), b"helloworld");
    }

    #[test]
    fn handles_exact_threshold() {
        let mut batcher = InputBatcher::new(4);
        assert!(batcher.push(b"abcd"));
        assert_eq!(batcher.take(), b"abcd");
    }

    #[test]
    fn handles_over_threshold() {
        let mut batcher = InputBatcher::new(4);
        assert!(batcher.push(b"abcdef"));
        assert_eq!(batcher.take(), b"abcdef");
    }

    #[test]
    fn handles_empty_push() {
        let mut batcher = InputBatcher::new(4);
        assert!(!batcher.push(b""));
        assert!(batcher.is_empty());
    }

    #[test]
    fn multiple_takes() {
        let mut batcher = InputBatcher::new(4);
        assert!(!batcher.push(b"ab"));
        assert_eq!(batcher.take(), b"ab");
        assert!(!batcher.push(b"cd"));
        assert_eq!(batcher.take(), b"cd");
    }
}
