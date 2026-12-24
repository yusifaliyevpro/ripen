//! Reads JSON while it arrives, so that a document of 40 MB never has to be in memory.

use std::io::{self, BufRead, BufReader, ErrorKind, Read};
use std::ops::ControlFlow::{self, Break, Continue};

use memchr::memchr2;

const BUFFER: usize = 32 * 1024;

pub struct JsonReader<R> {
    input: BufReader<R>,
    consumed: usize,
}

impl<R: Read> JsonReader<R> {
    pub fn new(input: R) -> Self {
        Self { input: BufReader::with_capacity(BUFFER, input), consumed: 0 }
    }

    /// How many bytes were read so far.
    pub fn consumed(&self) -> usize {
        self.consumed
    }

    /// What arrived and wasn't read yet. Never empty.
    fn buffer(&mut self) -> io::Result<&[u8]> {
        let buffer = self.input.fill_buf()?;
        if buffer.is_empty() { Err(ErrorKind::UnexpectedEof.into()) } else { Ok(buffer) }
    }

    fn consume(&mut self, length: usize) {
        self.input.consume(length);
        self.consumed += length;
    }

    /// The first byte of the next token.
    fn peek(&mut self) -> io::Result<u8> {
        loop {
            let buffer = self.buffer()?;
            match buffer.iter().position(|byte| !byte.is_ascii_whitespace()) {
                Some(index) => {
                    let byte = buffer[index];
                    self.consume(index);
                    return Ok(byte);
                }
                None => {
                    let length = buffer.len();
                    self.consume(length);
                }
            }
        }
    }

    fn expect(&mut self, expected: u8) -> io::Result<()> {
        if self.peek()? != expected {
            return Err(ErrorKind::InvalidData.into());
        }
        self.consume(1);
        Ok(())
    }

    pub fn string(&mut self) -> io::Result<String> {
        self.expect(b'"')?;
        let mut text = vec![b'"'];
        let mut is_escaped = false;
        loop {
            let buffer = self.buffer()?;
            if is_escaped {
                text.push(buffer[0]);
                self.consume(1);
                is_escaped = false;
                continue;
            }
            let end = memchr2(b'"', b'\\', buffer);
            let length = end.map_or(buffer.len(), |end| end + 1);
            text.extend_from_slice(&buffer[..length]);
            self.consume(length);
            match end.and(text.last()) {
                Some(b'"') => return Ok(serde_json::from_slice(&text)?),
                Some(_) => is_escaped = true,
                None => {}
            }
        }
    }

    /// Calls `visit` with every key of an object. It has to read or skip the value, or break, which
    /// ends the reading for good.
    pub fn object<B>(
        &mut self,
        mut visit: impl FnMut(&mut Self, String) -> io::Result<ControlFlow<B>>,
    ) -> io::Result<ControlFlow<B>> {
        self.expect(b'{')?;
        if self.peek()? == b'}' {
            self.consume(1);
            return Ok(Continue(()));
        }
        loop {
            let key = self.string()?;
            self.expect(b':')?;
            if let Break(value) = visit(self, key)? {
                return Ok(Break(value));
            }
            if self.peek()? == b'}' {
                self.consume(1);
                return Ok(Continue(()));
            }
            self.expect(b',')?;
        }
    }

    /// Like `object`, for reading all of it.
    pub fn entries(&mut self, mut visit: impl FnMut(&mut Self, String) -> io::Result<()>) -> io::Result<()> {
        self.object(|reader, key| visit(reader, key).map(Continue::<()>)).map(drop)
    }

    /// Skips a value without looking at what is in it.
    pub fn skip(&mut self) -> io::Result<()> {
        let first = self.peek()?;
        let is_scalar = !matches!(first, b'"' | b'{' | b'[');
        let (mut depth, mut in_string, mut is_escaped) = (0_usize, false, false);
        loop {
            let buffer = self.buffer()?;
            let (mut index, mut is_done) = (0, false);
            while index < buffer.len() && !is_done {
                if is_escaped {
                    is_escaped = false;
                    index += 1;
                } else if in_string {
                    let Some(end) = memchr2(b'"', b'\\', &buffer[index..]) else {
                        index = buffer.len();
                        break;
                    };
                    index += end + 1;
                    is_escaped = buffer[index - 1] == b'\\';
                    in_string = is_escaped;
                    is_done = !in_string && depth == 0;
                } else {
                    let byte = buffer[index];
                    if is_scalar && matches!(byte, b',' | b'}' | b']') {
                        is_done = true;
                        break;
                    }
                    index += 1;
                    match byte {
                        b'"' => in_string = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            is_done = depth == 0;
                        }
                        _ => {}
                    }
                }
            }
            self.consume(index);
            if is_done {
                return Ok(());
            }
        }
    }

    /// Reads up to `limit` more bytes. A connection can only be used again when nothing is left in it.
    pub fn drain(&mut self, limit: usize) {
        let _ = io::copy(&mut self.input.by_ref().take(limit as u64), &mut io::sink());
    }
}
