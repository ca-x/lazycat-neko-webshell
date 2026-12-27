//! Read-only records inside an authenticated, authorized terminal stream.
//! Not part of the legacy relay protocol. No routing or PTY input in this type.
use crate::messages::ProgramRecord;
use serde::{Deserialize, Serialize};

/// Leaves room for base64 and the envelope under `MAX_PLAINTEXT`.
pub const MAX_OUTPUT: usize = 32 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Frame {
    /// Nonzero, opaque, connection-local handle; not a grant or a session ID.
    pub stream: u64,
    /// Contiguous from zero, including control records. Not the Agent's cursor.
    pub sequence: u64,
    pub event: Event,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// Start a fresh VT with a tail replay. Never append to an old VT.
    Begin {
        cols: u16,
        rows: u16,
    },
    /// Original bytes via `crate::encode`, not decoded text or terminal replies.
    Output {
        data: String,
    },
    Live {},
    Layout {
        cols: u16,
        rows: u16,
    },
    /// Complete replacement, never a delta or a command.
    Programs {
        records: Vec<ProgramRecord>,
    },
    Exit {
        code: i32,
    },
    Revoked {},
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{decode, encode, pack, unpack};

    #[test]
    fn bounded_records_preserve_arbitrary_output_bytes() {
        let original: Vec<_> = (0..=255).cycle().take(MAX_OUTPUT).collect();
        let frame = Frame {
            stream: u64::MAX,
            sequence: u64::MAX,
            event: Event::Output {
                data: encode(&original),
            },
        };
        let bytes = pack(&frame).unwrap();
        let Event::Output { data } = unpack::<Frame>(&bytes).unwrap().event else {
            panic!()
        };
        assert_eq!(decode(&data, MAX_OUTPUT).unwrap(), original);
        assert!(
            unpack::<Frame>(br#"{"stream":1,"sequence":0,"event":{"type":"live","input":"hi"}}"#)
                .is_err()
        );
    }
}
