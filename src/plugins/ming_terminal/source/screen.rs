//! Translate the Agent stream, never inspect or answer PTY escape sequences.
use super::{Grid, Source};
use crate::proto::lazycat::webshell::v1::{AgentControlType, AgentFrame, AgentFrameType};
use anyhow::{Context, Result, bail, ensure};
use bytes::Bytes;
use neko_remoted_protocol::{
    encode,
    messages::ProgramRecord,
    screen::{Event, MAX_OUTPUT},
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "type", deny_unknown_fields)]
enum Status {
    #[serde(rename = "program-status")]
    Programs { records: Vec<ProgramRecord> },
}

impl Source {
    pub(super) fn verify_replay(&self, frame: &AgentFrame, complete: bool) -> Result<()> {
        let expected = if complete {
            AgentControlType::AGENT_CONTROL_TYPE_REPLAY_COMPLETE
        } else {
            AgentControlType::AGENT_CONTROL_TYPE_REPLAY_START
        };
        let control = frame.control.as_option().context("缺少 Agent 回放标记")?;
        ensure!(
            frame.r#type.as_ref().and_then(buffa::EnumValue::as_known)
                == Some(AgentFrameType::AGENT_FRAME_TYPE_TEXT)
                && control.r#type.as_ref().and_then(buffa::EnumValue::as_known) == Some(expected)
                && control.selector.as_deref() == Some(&self.target.selector)
                && control.pane_id.as_deref() == Some(&self.pane)
                && control.session_id.as_deref() == Some(&self.session),
            "Agent 回放与共享终端不匹配"
        );
        Ok(())
    }
}

#[derive(PartialEq)]
enum Phase {
    Begin,
    Replay,
    Live,
}

pub(super) struct Screen {
    phase: Phase,
    grid: Grid,
    current: Grid,
    output: Bytes,
}

impl Screen {
    pub(super) fn new(grid: Grid) -> Self {
        Self {
            phase: Phase::Begin,
            grid,
            current: grid,
            output: Bytes::new(),
        }
    }

    pub(super) fn live(&self) -> bool {
        self.phase == Phase::Live
    }

    pub(super) fn layout(&mut self, current: Grid) {
        self.current = current;
    }

    pub(super) fn pending(&mut self) -> Option<Event> {
        if self.phase == Phase::Begin {
            self.phase = Phase::Replay;
            let (cols, rows) = self.grid;
            return Some(Event::Begin { cols, rows });
        }
        if !self.output.is_empty() {
            let chunk = self.output.split_to(self.output.len().min(MAX_OUTPUT));
            return Some(Event::Output {
                data: encode(&chunk),
            });
        }
        if self.live() && self.current != self.grid {
            self.grid = self.current;
            let (cols, rows) = self.grid;
            return Some(Event::Layout { cols, rows });
        }
        None
    }

    pub(super) fn consume(&mut self, source: &Source, frame: AgentFrame) -> Result<Option<Event>> {
        match frame.r#type.as_ref().and_then(buffa::EnumValue::as_known) {
            Some(AgentFrameType::AGENT_FRAME_TYPE_BINARY) if !frame.control.is_set() => {
                self.output = frame.payload.context("缺少 Agent 输出")?.into();
                Ok(self.pending())
            }
            Some(AgentFrameType::AGENT_FRAME_TYPE_TEXT) if !self.live() => {
                source.verify_replay(&frame, true)?;
                self.phase = Phase::Live;
                Ok(Some(Event::Live {}))
            }
            Some(AgentFrameType::AGENT_FRAME_TYPE_TEXT) => {
                if let Some(control) = frame.control.as_option() {
                    ensure!(
                        control.r#type.as_ref().and_then(buffa::EnumValue::as_known)
                            == Some(AgentControlType::AGENT_CONTROL_TYPE_PROCESS_EXIT),
                        "未知 Agent 控制帧"
                    );
                    return Ok(Some(Event::Exit {
                        code: control.exit_code.context("缺少终端退出状态")?,
                    }));
                }
                // The live authority already supplies complete replacement tables.
                let Status::Programs { records } =
                    serde_json::from_slice(frame.payload.as_deref().context("缺少程序状态")?)?;
                ensure!(
                    records.len() <= neko_program_status::MAX_RECORDS,
                    "程序状态过多"
                );
                Ok(Some(Event::Programs { records }))
            }
            _ => bail!("未知 Agent 输出帧"),
        }
    }
}
