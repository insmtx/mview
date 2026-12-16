//! V1 方法清单与事件清单（与 ARCHITECTURE.md §6.2 对齐）。

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

macro_rules! string_enum {
    ($name:ident { $($variant:ident => $value:literal),+ $(,)? }) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum $name {
            $(
                #[serde(rename = $value)]
                $variant,
            )+
        }

        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $value),+
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl FromStr for $name {
            type Err = String;

            fn from_str(s: &str) -> Result<Self, Self::Err> {
                match s {
                    $($value => Ok($name::$variant),)+
                    other => Err(format!("unknown {}: {other}", stringify!($name))),
                }
            }
        }
    };
}

string_enum!(MethodName {
    DeviceRegister => "device.register",
    DeviceHeartbeat => "device.heartbeat",
    DeviceStatus => "device.status",

    SessionList => "session.list",
    SessionGet => "session.get",
    SessionCreate => "session.create",
    SessionDelete => "session.delete",
    SessionStart => "session.start",
    SessionStop => "session.stop",
    SessionRestart => "session.restart",

    PageNavigate => "page.navigate",
    PageReload => "page.reload",
    PageGoBack => "page.goBack",
    PageGoForward => "page.goForward",
    PageEvaluate => "page.evaluate",
    PageClick => "page.click",
    PageInput => "page.input",
    PageGetInfo => "page.getInfo",
    PageGetCookies => "page.getCookies",
    PageGetStorage => "page.getStorage",
    PageCaptureScreenshot => "page.captureScreenshot",

    SnapshotCreate => "snapshot.create",
    SnapshotGet => "snapshot.get",

    TemplateListSessions => "template.listSessions",
    TemplateListProxies => "template.listProxies",
});

string_enum!(EventName {
    SessionStateChanged => "session.state_changed",
    SessionCrashed => "session.crashed",
    PageLoaded => "page.loaded",
    SnapshotReady => "snapshot.ready",
    DeviceStatus => "device.status",
});
