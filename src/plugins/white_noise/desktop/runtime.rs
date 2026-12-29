use std::sync::Arc;

use neko_plugin::{
    BoxFuture, InvokeReply, InvokeRequest, PluginConfiguration, PluginError, Resources,
    RuntimePlugin,
};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::Mutex;

use super::arguments;

mod audio {
    include!("audio.rs");
}
mod playback {
    include!("playback.rs");
}
use playback::{Phase, Playback};

pub(super) fn build(_: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    Ok(Arc::new(WhiteNoise::default()))
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    White,
    Pink,
    Brown,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    kind: Kind,
    volume: u8,
    minutes: u16,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            kind: Kind::White,
            volume: 25,
            minutes: 25,
        }
    }
}

impl Settings {
    fn parse(payload: &[u8]) -> Result<Self, PluginError> {
        serde_json::from_slice::<Self>(payload)
            .ok()
            .filter(|s| s.volume <= 100 && s.minutes <= 180)
            .ok_or_else(|| PluginError::invalid_argument("bad focus sound parameters"))
    }
}

#[derive(Default)]
struct WhiteNoise(Mutex<Player>);

#[derive(Default)]
struct Player {
    settings: Settings,
    playback: Option<Playback>,
}

impl Player {
    fn phase(&self) -> Phase {
        self.playback.as_ref().map_or(Phase::Idle, Playback::phase)
    }

    async fn stop(&mut self) {
        if let Some(playback) = self.playback.take() {
            playback.stop().await;
        }
    }

    async fn invoke(&mut self, request: InvokeRequest) -> Result<InvokeReply, PluginError> {
        match request.operation.as_str() {
            "state" | "stop" => {
                arguments(&request, &[])?;
                if request.operation == "stop" {
                    self.stop().await;
                }
            }
            "start" => {
                let settings = Settings::parse(&request.payload)?;
                if matches!(self.phase(), Phase::Starting(_) | Phase::Playing(_)) {
                    return Err(PluginError::failed_precondition(
                        "focus sound already active",
                    ));
                }
                self.stop().await;
                self.settings = settings;
                self.playback = Some(Playback::start(settings, audio::open));
            }
            "update" => {
                let settings = Settings::parse(&request.payload)?;
                if let Some(playback) = &self.playback {
                    playback.update(settings, settings.minutes != self.settings.minutes);
                }
                self.settings = settings;
            }
            _ => return Err(PluginError::invalid_argument("unknown focus sound action")),
        }
        let phase = self.phase();
        let status = match phase {
            Phase::Idle => "idle",
            Phase::Starting(_) => "starting",
            Phase::Playing(_) => "playing",
            Phase::Elapsed => "elapsed",
            Phase::Failed(_) => "failed",
        };
        let remaining = match phase {
            Phase::Playing(Some(end)) => Some(
                end.saturating_duration_since(std::time::Instant::now())
                    .as_millis(),
            ),
            _ => None,
        };
        let Settings {
            kind,
            volume,
            minutes,
        } = self.settings;
        InvokeReply::json(
            "complete",
            &json!({
                "status": status, "kind": kind, "volume": volume, "minutes": minutes,
                "remainingMs": remaining,
                "error": if let Phase::Failed(code) = phase { Some(code) } else { None },
            }),
        )
    }
}

impl RuntimePlugin for WhiteNoise {
    fn id(&self) -> &'static str {
        include_str!("../id.txt").trim()
    }

    fn invoke(&self, request: InvokeRequest) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move { self.0.lock().await.invoke(request).await })
    }

    fn configure(&self, config: PluginConfiguration) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            if !config.enabled {
                self.shutdown().await?;
            }
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async {
            let mut player = self.0.lock().await;
            player.stop().await;
            player.settings = Settings::default();
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn request(operation: &str, args: Value) -> InvokeRequest {
        InvokeRequest {
            target: Default::default(),
            operation: operation.into(),
            payload: args.to_string().into_bytes(),
            content_type: "application/json".into(),
        }
    }

    #[tokio::test]
    async fn idle_commands_are_strict_and_never_create_a_worker() {
        let mut player = Player::default();
        for bad in [
            json!({"kind":"pink","volume":101,"minutes":0}),
            json!({"kind":"brown","volume":0,"minutes":181}),
            json!({"kind":"white","volume":-1,"minutes":10}),
            json!({"kind":"white","volume":1.5,"minutes":0}),
            json!({"kind":"file","volume":1,"minutes":0}),
            json!({"kind":"white","volume":1,"minutes":1,"url":"file:///ignored"}),
        ] {
            assert!(player.invoke(request("update", bad)).await.is_err());
        }
        for action in ["state", "stop", "playback", "catalog"] {
            assert!(
                player
                    .invoke(request(action, json!({"id":1})))
                    .await
                    .is_err()
            );
        }
        let args = json!({"kind":"brown","volume":100,"minutes":0});
        player.invoke(request("update", args)).await.unwrap();
        let state = player.invoke(request("state", json!({}))).await.unwrap();
        let snapshot: Value = serde_json::from_slice(&state.payload).unwrap();
        assert_eq!(
            snapshot,
            json!({"status":"idle","kind":"brown","volume":100,"minutes":0,"remainingMs":null,"error":null})
        );
        assert!(player.playback.is_none());
    }

    #[tokio::test]
    async fn stop_disable_and_shutdown_release_the_stream_before_returning() {
        let plugin = WhiteNoise::default();
        for action in ["stop", "disable", "shutdown"] {
            let (opened, ready) = tokio::sync::oneshot::channel();
            let (probe, mut dropped) = tokio::sync::oneshot::channel::<()>();
            let playback = Playback::start(Settings::default(), move |_| {
                let _ = opened.send(());
                Ok(probe)
            });
            plugin.0.lock().await.playback = Some(playback);
            ready.await.unwrap();
            plugin.configure(true.into()).await.unwrap();
            assert_eq!(
                dropped.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Empty)
            );
            match action {
                "stop" => {
                    plugin.invoke(request("stop", json!({}))).await.unwrap();
                }
                "disable" => plugin.configure(false.into()).await.unwrap(),
                _ => plugin.shutdown().await.unwrap(),
            }
            assert_eq!(
                dropped.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Closed)
            );
            assert_eq!(plugin.0.lock().await.phase(), Phase::Idle);
        }
    }
}
