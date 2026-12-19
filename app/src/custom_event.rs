//! Custom event type for desktop ruffle

use ruffle_core::events::PlayerNotification;
use ruffle_frontend_utils::content::ContentDescriptor;

use crate::gui::DialogDescriptor;
use crate::player::{LaunchOptions, PlayerRunnable};

pub enum OpenType {
    File,
    Directory,
}

/// User-defined events.
pub enum RuffleEvent {
    /// Indicates that a task is ready to be polled.
    TaskPoll(PlayerRunnable),

    /// Indicates that an asynchronous SWF metadata load has been completed.
    OnMetadata(ruffle_core::swf::HeaderExt),

    /// The user requested to pick and then open a file.
    BrowseAndOpen(Box<LaunchOptions>, OpenType),

    /// The user requested to open a movie.
    Open(ContentDescriptor, Box<LaunchOptions>),

    /// The user requested to close the current SWF.
    CloseFile,

    /// The user requested to enter full screen.
    EnterFullScreen,

    /// The user requested to exit full screen.
    ExitFullScreen,

    /// The user requested to exit Ruffle.
    ExitRequested,

    /// The user selected an item in the right-click context menu.
    ContextMenuItemClicked(usize),

    /// The user changed one of Grimlite Ri's client settings (right-click or menu bar).
    ClientSetting(crate::mugetsu::Setting),

    /// In-window client notice (graphics fallback, built-in GPU tip, performance offer).
    ClientNotice(crate::mugetsu::Notice),

    /// The movie wants to open a dialog.
    OpenDialog(DialogDescriptor),

    /// Ruffle core has a notification to handle.
    PlayerNotification(PlayerNotification),

    /// Export Ruffle Bundle from currently playing content and open save dialog.
    ExportBundle,

    /// Grimlite Ri: marshal a Flash ExternalInterface call onto the main/engine thread for a specific tab.
    GrimliteFlashCall(u64, grimlite_frontend::ruffle_host::FlashCallRequest),

    /// Grimlite Ri: user switched, opened, or closed an account tab.
    GrimliteTabAction(grimlite_egui::TabBarAction),

    /// Grimlite Ri: virtual key actions emitted by floating on-screen key buttons.
    GrimliteVirtualKeys(Vec<grimlite_bot::keys::VirtualKeyAction>),
}
