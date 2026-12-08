//! The kernel sends a uevent of the `drm` subsystem when a monitor is
//! plugged in or out, a `change` of the card with `HOTPLUG=1`, and an `add`
//! or a `remove` for a card or for a connector that comes and goes, like
//! one of a chain of monitors on 1 port. A thread reads them from a netlink
//! socket, the same under X11 and Wayland.

use std::{
    io::{Error, ErrorKind},
    mem::{size_of, zeroed},
    os::fd::{AsRawFd, FromRawFd, OwnedFd},
    thread::Builder,
};

use anyhow::{Context, Result, ensure};
use log::warn;

/// The group of the uevents of the kernel itself. udev sends its own copy
/// of each to group 2, in another format.
const KERNEL_GROUP: u32 = 1;

pub(super) fn start() -> Result<()> {
    let socket = open()?;
    Builder::new()
        .name("hilen-screens".into())
        .spawn(move || listen(&socket))
        .context("No thread for the screen watch")?;
    Ok(())
}

fn open() -> Result<OwnedFd> {
    // SAFETY: a call with plain arguments.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            libc::NETLINK_KOBJECT_UEVENT,
        )
    };
    ensure!(
        fd >= 0,
        "No netlink socket for the uevents: {}",
        Error::last_os_error()
    );
    // SAFETY: a new socket that nothing else owns.
    let socket = unsafe { OwnedFd::from_raw_fd(fd) };
    // SAFETY: a plain C struct, every field is valid as zeros.
    let mut address: libc::sockaddr_nl = unsafe { zeroed() };
    address.nl_family = libc::sa_family_t::try_from(libc::AF_NETLINK)?;
    address.nl_groups = KERNEL_GROUP;
    // SAFETY: an open socket and an address of the given size.
    let status = unsafe {
        libc::bind(
            socket.as_raw_fd(),
            (&raw const address).cast(),
            libc::socklen_t::try_from(size_of::<libc::sockaddr_nl>())?,
        )
    };
    ensure!(
        status == 0,
        "The netlink socket did not join the uevents of the kernel: {}",
        Error::last_os_error()
    );
    Ok(socket)
}

fn listen(socket: &OwnedFd) {
    let mut buffer = vec![0_u8; 8192];
    loop {
        // SAFETY: an open socket and a buffer of the given length.
        let read = unsafe { libc::recv(socket.as_raw_fd(), buffer.as_mut_ptr().cast(), buffer.len(), 0) };
        let Ok(length) = usize::try_from(read) else {
            let err = Error::last_os_error();
            if err.kind() == ErrorKind::Interrupted {
                continue;
            }
            warn!("The screen watch stops, the uevent socket gave: {err}");
            return;
        };
        if is_screen_change(&buffer[..length]) {
            super::changed("the kernel sent a drm uevent");
        }
    }
}

/// A uevent is `ACTION@DEVPATH`, then `KEY=VALUE` fields, each ending in 0.
fn is_screen_change(message: &[u8]) -> bool {
    let (mut drm, mut hotplug, mut came_or_went) = (false, false, false);
    for field in message.split(|byte| *byte == 0) {
        match field {
            b"SUBSYSTEM=drm" => drm = true,
            b"HOTPLUG=1" => hotplug = true,
            b"ACTION=add" | b"ACTION=remove" => came_or_went = true,
            _ => {}
        }
    }
    drm && (hotplug || came_or_went)
}

#[cfg(test)]
mod test {
    use super::{is_screen_change, open};

    fn uevent(fields: &[&str]) -> Vec<u8> {
        fields.iter().flat_map(|field| field.bytes().chain([0])).collect()
    }

    #[test]
    fn a_hotplug_of_a_drm_card_is_a_screen_change() {
        let message = uevent(&[
            "change@/devices/pci0000:00/0000:00:02.0/drm/card1",
            "ACTION=change",
            "DEVPATH=/devices/pci0000:00/0000:00:02.0/drm/card1",
            "SUBSYSTEM=drm",
            "HOTPLUG=1",
            "CONNECTOR=95",
            "DEVNAME=/dev/dri/card1",
            "SEQNUM=4521",
        ]);
        assert!(is_screen_change(&message));
    }

    #[test]
    fn a_connector_that_comes_or_goes_is_a_screen_change() {
        for action in ["add", "remove"] {
            let message = uevent(&[
                &format!("{action}@/devices/pci0000:00/0000:00:02.0/drm/card1/card1-DP-4"),
                &format!("ACTION={action}"),
                "DEVPATH=/devices/pci0000:00/0000:00:02.0/drm/card1/card1-DP-4",
                "SUBSYSTEM=drm",
            ]);
            assert!(is_screen_change(&message), "{action}");
        }
    }

    #[test]
    fn other_uevents_are_no_screen_change() {
        let usb = uevent(&[
            "add@/devices/pci0000:00/0000:00:14.0/usb1/1-2",
            "ACTION=add",
            "SUBSYSTEM=usb",
            "HOTPLUG=1",
        ]);
        let drm_without_plug = uevent(&[
            "change@/devices/pci0000:00/0000:00:02.0/drm/card1",
            "ACTION=change",
            "SUBSYSTEM=drm",
        ]);
        assert!(!is_screen_change(&usb));
        assert!(!is_screen_change(&drm_without_plug));
        assert!(!is_screen_change(&[]));
    }

    #[test]
    fn the_uevent_socket_opens() {
        open().expect("a netlink socket in the group of the kernel uevents");
    }
}
