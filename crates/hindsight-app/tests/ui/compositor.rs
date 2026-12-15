//! A private headless Wayland compositor with its own session bus, so the tests never touch the
//! developer's desktop. Everything lives in one directory that doubles as `XDG_RUNTIME_DIR`.

use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DISPLAY: &str = "hindsight-ui";
const STARTUP_TIMEOUT: Duration = Duration::from_secs(15);

/// The running compositor, its session bus and their runtime directory; dropping it stops both.
pub struct Compositor {
    dir: PathBuf,
    bus_address: String,
    children: Vec<Child>,
}

impl Compositor {
    /// Starts the session bus and the compositor, and waits until both are listening.
    pub fn start() -> Result<Compositor, String> {
        let dir = std::env::temp_dir().join(format!("hindsight-ui-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
        let bus_address = format!("unix:path={}", dir.join("bus").display());
        let mut compositor = Compositor {
            dir,
            bus_address,
            children: Vec::new(),
        };

        // mutter asserts on a missing session bus.
        let mut bus = Command::new("dbus-daemon");
        bus.args(["--session", "--nofork"])
            .arg(format!("--address={}", compositor.bus_address));
        compositor.spawn(bus, "bus")?;

        let mut mutter = Command::new("mutter");
        mutter
            .args(["--headless", "--wayland", "--no-x11"])
            .arg(format!("--wayland-display={DISPLAY}"))
            .args(["--virtual-monitor", "1280x800"])
            .env("XDG_RUNTIME_DIR", &compositor.dir)
            .env("DBUS_SESSION_BUS_ADDRESS", &compositor.bus_address)
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("DISPLAY");
        compositor.spawn(mutter, DISPLAY)?;
        Ok(compositor)
    }

    /// Starts `command` and waits for `socket` to appear in the runtime directory.
    fn spawn(&mut self, mut command: Command, socket: &str) -> Result<(), String> {
        let program = command.get_program().to_string_lossy().into_owned();
        let child = command
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot start {program}: {e} (the UI tests need it installed)"))?;
        self.children.push(child);
        let child = self.children.last_mut().expect("just pushed");
        let path = self.dir.join(socket);
        let deadline = Instant::now() + STARTUP_TIMEOUT;
        while !path.exists() {
            if let Ok(Some(status)) = child.try_wait() {
                return Err(format!("{program} exited early: {status}"));
            }
            if Instant::now() >= deadline {
                return Err(format!("{program} did not come up in time"));
            }
            thread::sleep(Duration::from_millis(20));
        }
        Ok(())
    }

    /// Runs `command` against the compositor and returns whether it succeeded.
    pub fn run(&self, mut command: Command) -> Result<bool, String> {
        command
            .env("XDG_RUNTIME_DIR", &self.dir)
            .env("DBUS_SESSION_BUS_ADDRESS", &self.bus_address)
            .env("WAYLAND_DISPLAY", DISPLAY)
            .env("GDK_BACKEND", "wayland")
            // The compositor has no GPU.
            .env("GSK_RENDERER", "cairo")
            .env("GSETTINGS_BACKEND", "memory")
            // There is no accessibility bus; the test backend keeps the properties set on
            // widgets readable.
            .env("GTK_A11Y", "test")
            .env_remove("DISPLAY")
            .env_remove("HINDSIGHT_PSEUDO_LOCALE");
        let status = command
            .status()
            .map_err(|e| format!("cannot run the tests: {e}"))?;
        Ok(status.success())
    }
}

impl Drop for Compositor {
    fn drop(&mut self) {
        for child in self.children.iter_mut().rev() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}
