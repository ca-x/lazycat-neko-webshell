use std::sync::Arc;

use neko_plugin::{
    BoxFuture, InvokeReply, InvokeRequest, PluginConfiguration, PluginError, Resources,
    RuntimePlugin,
};
use serde_json::json;

use super::{Reminder, TimerRecord, arguments};

#[expect(
    dead_code,
    reason = "WebShell notification callbacks are not desktop actions"
)]
mod engine {
    include!("../engine.rs");
}

pub(super) fn build(resources: &Resources) -> Result<Arc<dyn RuntimePlugin>, PluginError> {
    let record = resources.require::<TimerRecord>("storage")?;
    let reminder = resources.require::<Reminder>("notifications")?;
    Ok(Arc::new(Pomodoro {
        manager: engine::PomodoroManager::new(record.clone(), reminder.clone()),
        record,
        reminder,
    }))
}

struct Pomodoro {
    manager: engine::PomodoroManager,
    record: Arc<TimerRecord>,
    reminder: Arc<Reminder>,
}

impl Pomodoro {
    fn clear(&self) {
        self.record.clear();
        self.reminder.clear();
    }
}

impl RuntimePlugin for Pomodoro {
    fn id(&self) -> &'static str {
        "pomodoro"
    }

    fn invoke(&self, request: InvokeRequest) -> BoxFuture<'_, Result<InvokeReply, PluginError>> {
        Box::pin(async move {
            let allowed: &[&str] = match request.operation.as_str() {
                "start" => &["minutes", "rounds", "currentRound"],
                _ => &[],
            };
            let args = arguments(&request, allowed)?;
            let state = match request.operation.as_str() {
                "state" => self.manager.state(),
                "start" => {
                    let start: engine::StartPomodoroRequest = serde_json::from_value(args)
                        .map_err(|_| {
                            PluginError::invalid_argument("bad pomodoro start parameters")
                        })?;
                    self.manager.start_round(
                        start.minutes,
                        start.rounds.unwrap_or(4),
                        start.current_round.unwrap_or(1),
                    )
                }
                "stop" => self.manager.stop(),
                "dismiss" => self.manager.dismiss_completed(),
                _ => return Err(PluginError::invalid_argument("unknown pomodoro action")),
            }
            .map_err(|err| PluginError::internal(err.to_string()))?;
            if state.notification_id.is_none() {
                self.reminder.clear();
            }
            InvokeReply::json("complete", &json!(state))
        })
    }

    fn configure(&self, config: PluginConfiguration) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async move {
            if !config.enabled {
                self.clear();
            }
            Ok(())
        })
    }

    fn shutdown(&self) -> BoxFuture<'_, Result<(), PluginError>> {
        Box::pin(async {
            self.clear();
            Ok(())
        })
    }
}
