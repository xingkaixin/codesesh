use super::{ChildSummary, Parser, parse, rollout};
use crate::{agents::jsonl, model::SessionDetail, pricing::Pricing};
use anyhow::Result;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

#[cfg(not(test))]
const CHECKPOINT_MIN_BYTES: u64 = 1024 * 1024;
#[cfg(test)]
const CHECKPOINT_MIN_BYTES: u64 = 1;
const CHECKPOINT_LIMIT: usize = 6;
const CHECKPOINT_TAIL_BYTES: usize = 64;

/// Parser state for the few large rollouts still being written, and child summaries.
#[derive(Default)]
pub struct Checkpoints {
    pub(super) parsers: Vec<(PathBuf, Checkpoint)>,
    pub(super) children: HashMap<PathBuf, ChildSummary>,
}

pub(super) struct Checkpoint {
    physical: PathBuf,
    offset: u64,
    tail: Vec<u8>,
    generation: u64,
    parser: Parser,
}

impl Checkpoints {
    pub(super) fn take(&mut self, logical: &Path) -> Option<Checkpoint> {
        self.parsers
            .iter()
            .position(|(key, _)| key == logical)
            .map(|index| self.parsers.remove(index).1)
    }

    pub(super) fn push(&mut self, logical: PathBuf, checkpoint: Checkpoint) {
        self.parsers.push((logical, checkpoint));
        if self.parsers.len() > CHECKPOINT_LIMIT {
            self.parsers.remove(0);
        }
    }

    pub(super) fn parse_one(
        path: &Path,
        previous: Option<Checkpoint>,
        titles: &HashMap<String, String>,
        pricing: &Pricing,
    ) -> Result<(Option<SessionDetail>, Option<Checkpoint>)> {
        let Some(physical) = rollout::physical_path(path)?
            .filter(|physical| physical.extension().is_some_and(|ext| ext == "jsonl"))
        else {
            return Ok((parse(path, titles, pricing)?, None));
        };
        let Ok(mut file) = File::open(&physical) else {
            return Ok((parse(path, titles, pricing)?, None));
        };
        let metadata = file.metadata()?;
        let len = metadata.len();
        if len < CHECKPOINT_MIN_BYTES || !jsonl::recently_written(&metadata) {
            return Ok((parse(path, titles, pricing)?, None));
        }
        let mut resumed = None;
        if let Some(checkpoint) = previous
            && checkpoint.physical == physical
            && checkpoint.generation == pricing.generation()
            && checkpoint.offset <= len
            && let Some(tail_start) = checkpoint.offset.checked_sub(checkpoint.tail.len() as u64)
        {
            let mut tail = vec![0; checkpoint.tail.len()];
            file.seek(SeekFrom::Start(tail_start))?;
            file.read_exact(&mut tail)?;
            if tail == checkpoint.tail {
                resumed = Some(checkpoint);
            }
        }
        let (mut parser, mut offset, mut tail) = match resumed {
            Some(checkpoint) => (Some(checkpoint.parser), checkpoint.offset, checkpoint.tail),
            None => (None, 0, Vec::new()),
        };
        file.seek(SeekFrom::Start(offset))?;
        let mut reader = BufReader::with_capacity(64 * 1024, file);
        let mut line = String::new();
        let mut partial = None;
        loop {
            line.clear();
            let read = jsonl::read_line_with_tail(
                &mut reader,
                &mut line,
                &mut tail,
                CHECKPOINT_TAIL_BYTES,
            )?;
            if read == 0 {
                break;
            }
            // Codex may still be writing the last line; resume before it.
            if !line.ends_with('\n') {
                partial = Some(std::mem::take(&mut line));
                break;
            }
            let state = match &mut parser {
                Some(state) => state,
                None => match Parser::new(path, &physical, &line)? {
                    Some(state) => parser.insert(state),
                    None => return Ok((None, None)),
                },
            };
            state.feed(&line, pricing);
            offset += read as u64;
        }
        let Some(parser) = parser else {
            return Ok((parse(path, titles, pricing)?, None));
        };
        let detail = if let Some(line) = &partial {
            let mut current = parser.clone();
            current.feed(line, pricing);
            current.finish(titles)
        } else {
            parser.snapshot(titles)
        };
        Ok((
            detail,
            Some(Checkpoint {
                physical,
                offset,
                tail,
                generation: pricing.generation(),
                parser,
            }),
        ))
    }

    pub fn parse(
        &mut self,
        path: &Path,
        titles: &HashMap<String, String>,
        pricing: &Pricing,
    ) -> Result<Option<SessionDetail>> {
        let logical = rollout::logical_path(path);
        let previous = self.take(&logical);
        let (detail, next) = Self::parse_one(path, previous, titles, pricing)?;
        if let Some(checkpoint) = next {
            self.push(logical, checkpoint);
        }
        Ok(detail)
    }

    /// A rollout that stops being written raises no further change, so scans release it here.
    pub fn release_idle(&mut self) {
        self.parsers.retain(|(_, checkpoint)| {
            std::fs::metadata(&checkpoint.physical)
                .is_ok_and(|metadata| jsonl::recently_written(&metadata))
        });
    }
}
