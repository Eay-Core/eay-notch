//! The Tools tab: quick actions, clipboard helpers, the note and how busy the computer is.

use super::{Msg, Notch, Tab};
use crate::core::json;
use crate::core::shelf::Clip;
use crate::platform::{self, Load, QuickAction, ocr, pasteboard, system};
use std::net::UdpSocket;
use std::time::Duration;

#[derive(Clone, PartialEq, Eq, Hash)]
pub enum ToolMsg {
    Run(QuickAction),
    ToggleAwake,
    Awake(Result<bool, String>),
    /// Text, and what to say once it is copied.
    Copy(String, String),
    /// Lets the user select a part of the screen and copies the text in it.
    ScreenText,
    FormatJson,
    PlainText,
    Address,
    PasteToNote,
    Pasted(Option<String>),
    ClearNote,
    Load(Load),
}

#[derive(Default)]
pub struct Tools {
    pub note: String,
    /// Keeping the computer from sleeping.
    pub awake: bool,
    pub load: Option<Load>,
    /// The next `load` is on its way.
    loading: bool,
}

impl Notch {
    pub(super) fn update_tools(&mut self, msg: ToolMsg) {
        match msg {
            ToolMsg::Run(action) => self.run_tool(move || system::run_quick_action(action)),
            ToolMsg::ToggleAwake => {
                let on = !self.tools.awake;
                self.run(move |_| Msg::Tool(ToolMsg::Awake(system::set_awake(on).map(|()| on))));
            }
            ToolMsg::Awake(Ok(on)) => {
                self.tools.awake = on;
                self.error = None;
                self.feedback = Some(format!("Your {} {}", platform::DEVICE, if on { "stays awake" } else { "can sleep again" }));
            }
            ToolMsg::Awake(Err(e)) => self.error = Some(e),
            ToolMsg::Copy(text, label) => self.run_tool(move || copy(text).map(|()| label)),
            ToolMsg::ScreenText => {
                // The panel must not be in the picture.
                self.set_expanded(false);
                self.run_tool(|| {
                    let text = ocr::screen_text()?;
                    if text.is_empty() {
                        return Err("There is no text in that part of the screen".into());
                    }
                    let count = text.chars().count();
                    copy(text)?;
                    let done = format!("Copied {count} characters from the screen");
                    system::notify("eay-notch", &done);
                    Ok(done)
                });
            }
            ToolMsg::FormatJson => self.run_tool(|| {
                let tidy = json::format(&copied()?).ok_or("The copied text is not JSON")?;
                copy(tidy).map(|()| "Formatted the copied JSON".into())
            }),
            ToolMsg::PlainText => self.run_tool(|| copy(copied()?).map(|()| "Removed the formatting of the copied text".into())),
            ToolMsg::Address => self.run_tool(|| {
                let address = local_address().ok_or("This computer is not on a network")?;
                copy(address.clone()).map(|()| format!("Copied {address}"))
            }),
            ToolMsg::PasteToNote => self.run(|_| Msg::Tool(ToolMsg::Pasted(pasteboard::text()))),
            ToolMsg::Pasted(Some(text)) => {
                self.feedback = Some(format!("Pasted {} characters", text.chars().count()));
                self.tools.note = text;
                self.error = None;
            }
            ToolMsg::Pasted(None) => self.error = Some("There is no text on the clipboard".into()),
            ToolMsg::ClearNote => self.tools.note.clear(),
            ToolMsg::Load(load) => {
                self.tools.load = Some(load);
                self.tools.loading = false;
            }
        }
    }

    fn run_tool(&self, work: impl FnOnce() -> Result<String, String> + Send + 'static) {
        self.run(move |_| work().map_or_else(Msg::Failed, Msg::Feedback));
    }

    /// Reads how busy the computer is while the Tools tab is on screen. Called every frame.
    pub(super) fn step_load(&mut self) {
        if self.expanded && self.tab == Tab::Tools && !self.tools.loading && self.handle.is_some() {
            self.tools.loading = true;
            let pause = if self.tools.load.is_some() { 2 } else { 0 };
            self.run(move |_| {
                std::thread::sleep(Duration::from_secs(pause));
                Msg::Tool(ToolMsg::Load(system::read_load()))
            });
        }
    }
}

fn copied() -> Result<String, String> {
    pasteboard::text().ok_or_else(|| "There is no text on the clipboard".into())
}

fn copy(text: String) -> Result<(), String> {
    pasteboard::copy(&Clip::Text(text))
}

/// The address other devices on the network reach this computer at. Connecting a UDP socket only
/// picks the network, and sends nothing.
fn local_address() -> Option<String> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("192.0.2.1:9").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}
