//! Owned QC touch UI for the 800×480 display: screen framework (navigation
//! stack, touch gestures, scroll lists, keyboard, dialogs, toasts, knob and
//! footswitch routing), every screen, and the view models the application
//! fills. Commands are requests, never acknowledgements of loads or saves.
#![forbid(unsafe_code)]

mod actions;
mod bluetooth;
mod boot_select;
mod control;
mod custom_mode;
mod damage;
mod draw;
mod extensions;
mod free_grid;
mod layout;
mod mappings;
mod png;
mod remote;
mod render;
mod screens;
mod settings;
mod ssh;
mod state;
mod types;
mod view;
mod widgets;

pub use bluetooth::{BluetoothDevice, BluetoothView};
pub use boot_select::{BootChoice, BootMenu};
pub use control::*;
pub use custom_mode::*;
pub use damage::Renderer;
pub use extensions::*;
pub use free_grid::{
    CANVAS_COLUMNS, CANVAS_ROWS, CanvasBlock, CanvasCell, FreeGridCommand, FreeGridView, IoBlock,
    MAX_CANVAS_BLOCKS, MAX_IO_BLOCKS, MAX_WIRES, SAMPLE_RATE, WIRE_UNITY, WireEnd, WireId,
    WireView,
};
pub use mappings::*;
pub use png::{PngColour, png};
pub use remote::{RemoteRestore, RemoteView, ToastView};
pub use render::{Frame, HEIGHT, PRESET_GRID_HEIGHT, PRESET_GRID_WIDTH, WIDTH};
pub use settings::{
    DeviceAction, InputJack, IoTab, LoopJack, OutputJack, PEDAL_TUNER_THRESHOLDS, SettingId,
    SettingKind, SettingValue, SettingsGroup, SettingsPage,
};
pub use settings::{EqBand, EqTab, ExcessDownloads};
pub use ssh::{SshKeyView, SshView};
pub use state::{HitRegion, UiState};
pub use types::*;
pub use view::*;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_frames;
#[cfg(test)]
mod tests_free_grid;
#[cfg(test)]
mod tests_polish;
