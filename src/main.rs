// GUI binary: no console window when launched from Explorer or the shortcut.
#![cfg_attr(windows, windows_subsystem = "windows")]

include!("app.rs");
