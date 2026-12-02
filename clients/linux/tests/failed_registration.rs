//! A launch that cannot register ends by itself.
//!
//! Registration fails when the bus refuses the call: a snap's launch whose running app is outside
//! the snap (AppArmor), or a bus whose policy refuses the name. GLib then returns from
//! `g_application_run` without a main loop, and the process used to wait forever, one left behind
//! for every mail link clicked. A private `dbus-daemon` whose policy lets nobody own a name
//! reproduces the refusal without a sandbox.

use std::{
    fs,
    path::Path,
    process::{Child, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

/// Long enough for a debug build to start and give up; a launch that hangs never gets there.
const DEADLINE: Duration = Duration::from_secs(20);

/// A session bus of its own, ended with the test.
struct Bus {
    daemon: Child,
    address: String,
}

impl Drop for Bus {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
    }
}

fn bus_refusing_every_name(dir: &Path) -> Bus {
    let socket = dir.join("bus");
    let config = dir.join("bus.conf");
    let address = format!("unix:path={}", socket.display());
    fs::write(
        &config,
        format!(
            r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>{address}</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*"/>
    <allow own="*"/>
    <allow receive_sender="*"/>
  </policy>
  <policy context="mandatory">
    <deny own="*"/>
  </policy>
</busconfig>
"#
        ),
    )
    .expect("write the bus config");
    let mut daemon = Command::new("dbus-daemon")
        .arg(format!("--config-file={}", config.display()))
        .arg("--nofork")
        .stdout(Stdio::null())
        .spawn()
        .expect("this test needs dbus-daemon (the dbus-daemon package) on PATH");
    let started = Instant::now();
    while !socket.exists() {
        if let Some(status) = daemon.try_wait().expect("poll dbus-daemon") {
            panic!("dbus-daemon exited {status} before opening its socket");
        }
        assert!(
            started.elapsed() < DEADLINE,
            "dbus-daemon did not open its socket"
        );
        thread::sleep(Duration::from_millis(20));
    }
    Bus { daemon, address }
}

#[test]
fn a_launch_the_bus_refuses_exits_instead_of_waiting_forever() {
    let dir = tempfile::tempdir().expect("a scratch directory");
    let bus = bus_refusing_every_name(dir.path());
    let mut launch = Command::new(env!("CARGO_BIN_EXE_mailcal-linux"))
        .arg("mailto:someone@test.local")
        .env("DBUS_SESSION_BUS_ADDRESS", &bus.address)
        .env("MAILCAL_DEV_ACCOUNT", "demo")
        .env("XDG_CONFIG_HOME", dir.path().join("config"))
        .env("XDG_DATA_HOME", dir.path().join("data"))
        .env("XDG_STATE_HOME", dir.path().join("state"))
        .env("XDG_CACHE_HOME", dir.path().join("cache"))
        // It must never reach a display: registration comes first, and a launch that got past it
        // would otherwise open a window on the developer's desktop.
        .env_remove("WAYLAND_DISPLAY")
        .env_remove("DISPLAY")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the client");

    let started = Instant::now();
    let status = loop {
        if let Some(status) = launch.try_wait().expect("poll the launch") {
            break Some(status);
        }
        if started.elapsed() > DEADLINE {
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    if status.is_none() {
        let _ = launch.kill();
    }
    let output = launch
        .wait_with_output()
        .expect("collect the launch's output");
    let stderr = String::from_utf8_lossy(&output.stderr);
    let status = status.unwrap_or_else(|| {
        panic!("a launch that could not register was still running after {DEADLINE:?}: {stderr}")
    });
    assert!(
        stderr.contains("Failed to register"),
        "the bus refused the registration: {stderr}"
    );
    assert_eq!(status.code(), Some(1), "{stderr}");
}
