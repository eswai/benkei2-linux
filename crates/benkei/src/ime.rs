//! fcitx5 over D-Bus: read whether kana input is on, and switch it.

use engine::ImeMode;

use crate::log;

#[zbus::proxy(
    interface = "org.fcitx.Fcitx.Controller1",
    default_service = "org.fcitx.Fcitx5",
    default_path = "/controller"
)]
trait Controller {
    /// 0 = no input context, 1 = inactive (direct input), 2 = active.
    fn state(&self) -> zbus::Result<i32>;
    fn activate(&self) -> zbus::Result<()>;
    fn deactivate(&self) -> zbus::Result<()>;
}

/// A lazily (re)connected fcitx5 client. Failures leave the mode as direct
/// input, so Benkei never converts when the IME cannot be reached.
pub struct Ime {
    proxy: Option<ControllerProxyBlocking<'static>>,
}

impl Ime {
    pub fn new() -> Self {
        Ime { proxy: None }
    }

    fn proxy(&mut self) -> Option<&ControllerProxyBlocking<'static>> {
        if self.proxy.is_none() {
            // Calls run on the key-handling thread: a hung fcitx5 must not
            // freeze the grabbed keyboard for zbus's default 25 s.
            let conn = zbus::blocking::connection::Builder::session()
                .ok()?
                .method_timeout(std::time::Duration::from_millis(200))
                .build()
                .ok()?;
            self.proxy = ControllerProxyBlocking::new(&conn).ok();
        }
        self.proxy.as_ref()
    }

    fn call<T>(&mut self, f: impl Fn(&ControllerProxyBlocking<'static>) -> zbus::Result<T>) -> Option<T> {
        let result = f(self.proxy()?);
        match result {
            Ok(v) => Some(v),
            Err(e) => {
                log::debug(&format!("fcitx5: {e}"));
                // Reconnect next time (fcitx5 may have restarted).
                self.proxy = None;
                None
            }
        }
    }

    pub fn mode(&mut self) -> ImeMode {
        match self.call(|p| p.state()) {
            Some(2) => ImeMode::Ja,
            _ => ImeMode::En,
        }
    }

    pub fn set(&mut self, on: bool) {
        let _ = self.call(|p| if on { p.activate() } else { p.deactivate() });
    }

    pub fn reachable(&mut self) -> bool {
        self.call(|p| p.state()).is_some()
    }
}
