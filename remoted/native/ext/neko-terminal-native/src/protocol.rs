//! Narrow desktop bridge. No caller-chosen program, file, socket, command or
//! remote endpoint. Only the outcome of a handoff crosses back into the UI.
use nsh_core::prelude::*;

#[cfg(target_os = "linux")]
mod association;
#[cfg(target_os = "linux")]
mod files;
#[cfg(target_os = "linux")]
pub(crate) mod identity;

#[derive(Clone, Default, JsObject)]
pub struct AssociationStatus {
    pub state: String,
    pub owned: bool,
}

#[derive(Clone, Default, JsObject)]
pub struct MingStatus {
    pub path: String,
    pub sha256: String,
    pub identity: String,
    pub trusted: bool,
    pub pinned: bool,
}

/// Account-level URI association and one-shot handoff for Linux.
#[module]
pub struct DesktopProtocol;

#[module]
impl DesktopProtocol {
    /// Check, register, repair or unregister only this Linux installation.
    pub async fn association(action: String) -> AssociationStatus {
        #[cfg(target_os = "linux")]
        if let Ok(Some(status)) = blocking(move || association::manage(&action)).await {
            return status;
        }
        #[cfg(not(target_os = "linux"))]
        let _ = action;
        AssociationStatus {
            state: "error".into(),
            owned: false,
        }
    }

    /// Inspect the current ming: handler, confirm its exact previously shown
    /// identity, or forget the pin. A link never calls confirm.
    pub async fn ming(action: String, identity: String) -> Option<MingStatus> {
        #[cfg(target_os = "linux")]
        return blocking(move || self::identity::manage(&action, &identity))
            .await
            .ok()
            .flatten();
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (action, identity);
            None
        }
    }

    /// No arguments means cold start. Subsequent GApplication launches supply
    /// exactly the forwarded argument vector, without argv[0].
    pub async fn launch(args: Option<Vec<String>>) -> String {
        #[cfg(target_os = "linux")]
        {
            let args = args.unwrap_or_else(|| {
                std::env::args_os()
                    .skip(1)
                    .take(2)
                    .map(|a| a.into_string().unwrap_or_default())
                    .collect()
            });
            if args.is_empty() {
                return "idle".into();
            }
            if let [uri] = args.as_slice()
                && crate::handoff::valid_uri(uri)
            {
                let uri = uri.clone();
                if let Ok(Some(hint)) =
                    background(async move { crate::handoff::receive(&uri).await }).await
                {
                    crate::remote::offer(hint);
                    return "received".into();
                }
                return "rejected".into();
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = args;
        "ignored".into()
    }
}
