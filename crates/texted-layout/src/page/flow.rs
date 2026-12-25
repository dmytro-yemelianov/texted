//! Streaming graphemes and physical paragraph boundaries over an immutable rope.
//! No paragraph or document is flattened, including unusually long clusters.
use super::{ShapedCluster, Shaper};
use std::{collections::VecDeque, ops::Range};
use texted_buffer::BufferSnapshot;
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Break {
    Wrap,
    Line,
    Paragraph,
    End,
}
#[derive(Clone)]
pub(super) struct Token {
    pub shaped: Option<ShapedCluster>,
    pub ch: char,
    pub source: Range<usize>,
    pub space: bool,
    pub units: f32,
    pub cluster: bool,
    pub ending: Option<Break>,
}
impl Token {
    pub fn width(&self, em: f32, advance: &dyn Fn(char) -> f32) -> f32 {
        self.shaped
            .as_ref()
            .map_or_else(|| self.units * advance(self.ch), |s| s.advance * em)
    }
}
pub(super) struct Row {
    pub tokens: Vec<Token>,
    pub end: usize,
    pub ending: Break,
}
pub(super) struct Stream<'a> {
    snapshot: &'a BufferSnapshot,
    pub shaper: Option<&'a Shaper<'a>>,
    pending: VecDeque<Token>,
    cancelled: &'a dyn Fn() -> bool,
    pub at: usize,
    cursor: GraphemeCursor,
}
impl<'a> Stream<'a> {
    pub fn new(snapshot: &'a BufferSnapshot, at: usize, cancelled: &'a dyn Fn() -> bool) -> Self {
        Self {
            snapshot,
            shaper: None,
            pending: VecDeque::new(),
            cancelled,
            at,
            cursor: GraphemeCursor::new(
                snapshot.content.char_to_byte(at),
                snapshot.content.len_bytes(),
                true,
            ),
        }
    }
    pub fn seek(&mut self, at: usize) {
        self.pending.clear();
        self.at = at;
        self.cursor
            .set_cursor(self.snapshot.content.char_to_byte(at));
    }
    /// Skip whitespace-only physical lines; indentation on a nonblank line stays.
    pub fn skip_blank(&mut self) -> Result<bool, ()> {
        let before = self.at;
        let mut end = before;
        for (i, ch) in self.snapshot.content.slice(before..).chars().enumerate() {
            if i % 1024 == 0 && (self.cancelled)() {
                return Err(());
            }
            if !ch.is_whitespace() {
                break;
            }
            if ch == '\n' {
                end = before + i + 1;
            }
            if before + i + 1 == self.snapshot.content.len_chars() {
                end = before + i + 1;
            }
        }
        self.seek(end);
        Ok(end != before)
    }
    pub fn next(&mut self) -> Result<Option<Token>, ()> {
        if let Some(token) = self.pending.pop_front() {
            self.at = token.source.end;
            self.cursor
                .set_cursor(self.snapshot.content.char_to_byte(self.at));
            return Ok(Some(token));
        }
        let Some(shape) = self.shaper else {
            return self.raw_next();
        };
        let start = self.at;
        let Some(first) = self.raw_next()? else {
            return Ok(None);
        };
        if first.space || first.ending.is_some() || first.source.len() > 512 {
            return Ok(Some(first));
        }
        let mut end = self.at;
        while end - start < 512 {
            let before = self.at;
            let Some(next) = self.raw_next()? else { break };
            if next.space || next.ending.is_some() || next.source.len() > 512 {
                self.seek(before);
                break;
            }
            end = self.at;
        }
        let text = self.snapshot.content.slice(start..end).to_string();
        let shaped = shape(&text);
        if (self.cancelled)() {
            return Err(());
        }
        self.seek(start);
        if shaped.is_empty() {
            return self.raw_next();
        }
        for run in shaped {
            let span = (start + run.source.start)..(start + run.source.end);
            let cluster = run.cluster.glyphs.iter().any(|g| g.id == 0);
            self.pending.push_back(Token {
                ch: self.snapshot.content.char(span.start),
                source: span,
                space: false,
                units: 1.0,
                cluster,
                ending: None,
                shaped: Some(run.cluster),
            });
        }
        self.next()
    }
    pub(super) fn raw_next(&mut self) -> Result<Option<Token>, ()> {
        if (self.cancelled)() {
            return Err(());
        }
        let rope = &self.snapshot.content;
        if self.at >= rope.len_chars() {
            return Ok(None);
        }
        let start = self.at;
        let chunk_at = self.cursor.cur_cursor();
        let mut overlap: Option<(String, usize)> = None;
        let boundary = loop {
            if (self.cancelled)() {
                return Err(());
            }
            let (chunk, base) = match &overlap {
                Some((text, base)) => (text.as_str(), *base),
                None => {
                    let (chunk, base, _, _) = rope.chunk_at_byte(chunk_at);
                    (chunk, base)
                }
            };
            match self.cursor.next_boundary(chunk, base) {
                Ok(Some(end)) => break end,
                Ok(None) => return Ok(None),
                Err(GraphemeIncomplete::NextChunk) => {
                    // Supply overlap at chunk seams: the segmenter's regional-
                    // indicator context must not count the same prefix twice.
                    // This holds at most two rope chunks, even for a huge cluster.
                    let end = base + chunk.len();
                    let (previous, start, _, _) = rope.chunk_at_byte(end - 1);
                    let (next, _, _, _) = rope.chunk_at_byte(end);
                    overlap = Some((format!("{previous}{next}"), start));
                }
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context, base, _, _) = rope.chunk_at_byte(end - 1);
                    self.cursor.provide_context(&context[..end - base], base);
                }
                Err(_) => unreachable!("forward cursor receives consistent rope chunks"),
            }
        };
        self.at = rope.byte_to_char(boundary);
        let first = rope.char(start);
        let mut space = true;
        for (i, ch) in rope.slice(start..self.at).chars().enumerate() {
            if i % 1024 == 0 && (self.cancelled)() {
                return Err(());
            }
            space &= ch.is_whitespace();
        }
        let newline = first == '\n'
            || (first == '\r' && self.at - start == 2 && rope.char(start + 1) == '\n');
        let ending = if newline {
            Some(if self.skip_blank()? {
                Break::Paragraph
            } else if self.at == rope.len_chars() {
                Break::End
            } else {
                Break::Line
            })
        } else {
            None
        };
        let cluster = !space && self.at - start > 1;
        Ok(Some(Token {
            shaped: None,
            ch: if newline {
                '\n'
            } else if space {
                ' '
            } else if cluster {
                '\u{fffd}'
            } else {
                first
            },
            source: start..self.at,
            space,
            units: if first == '\t' { 4.0 } else { 1.0 },
            cluster,
            ending,
        }))
    }
    pub fn row(
        &mut self,
        available: f32,
        em: f32,
        advance: &dyn Fn(char) -> f32,
    ) -> Result<Row, ()> {
        let mut tokens = Vec::new();
        let mut width = 0.0;
        let mut last_space = None;
        loop {
            let before = self.at;
            let Some(token) = self.next()? else {
                return Ok(Row {
                    tokens,
                    end: self.at,
                    ending: Break::End,
                });
            };
            if let Some(ending) = token.ending {
                return Ok(Row {
                    tokens,
                    end: self.at,
                    ending,
                });
            }
            // Spaces hang past the edge, so a word that fits stays on its row.
            if !token.space && width + token.width(em, advance) > available && !tokens.is_empty() {
                if let Some((count, at)) = last_space {
                    tokens.truncate(count);
                    self.seek(at);
                } else {
                    self.seek(before);
                }
                return Ok(Row {
                    tokens,
                    end: self.at,
                    ending: Break::Wrap,
                });
            }
            width += token.width(em, advance);
            if token.space {
                last_space = Some((tokens.len() + 1, self.at));
            }
            tokens.push(token);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_word_that_fits_keeps_its_row_when_only_its_space_overflows() {
        let rows = |text: &str, available: f32| {
            let snapshot = texted_buffer::TextBuffer::from_string(text.into()).create_snapshot();
            let mut stream = Stream::new(&snapshot, 0, &|| false);
            let mut rows = Vec::new();
            loop {
                let row = stream.row(available, 1.0, &|_| 1.0).unwrap();
                rows.push(row.tokens.iter().map(|t| t.ch).collect::<String>());
                if row.ending == Break::End {
                    return rows;
                }
            }
        };
        assert_eq!(rows("аб вг де", 5.0), ["аб вг ", "де"]);
        assert_eq!(rows("аб вг де", 5.5), ["аб вг ", "де"]);
        assert_eq!(rows("аб вг де", 4.0), ["аб ", "вг ", "де"]);
        assert_eq!(rows("слово   ще", 5.0), ["слово   ", "ще"]);
        assert_eq!(rows("слово \nще", 5.0), ["слово ", "ще"]);
        assert_eq!(rows("довгеслово", 5.0), ["довге", "слово"]);
    }
}
