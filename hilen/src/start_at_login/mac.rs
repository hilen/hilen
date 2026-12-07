use anyhow::{Result, anyhow, bail};
use objc2::runtime::AnyClass;
use objc2_service_management::{SMAppService, SMAppServiceStatus};

// The class came with macOS 13, a call on an older system would find no class.
fn service_status() -> Option<SMAppServiceStatus> {
    AnyClass::get(c"SMAppService")?;
    Some(unsafe { SMAppService::mainAppService().status() })
}

pub(super) fn is_on() -> bool {
    service_status() == Some(SMAppServiceStatus::Enabled)
}

pub(super) fn set(on: bool) -> Result<()> {
    let Some(status) = service_status() else {
        bail!("start at login needs macOS 13 or newer");
    };
    if !on && status == SMAppServiceStatus::NotRegistered {
        return Ok(());
    }
    let service = unsafe { SMAppService::mainAppService() };
    let done = unsafe {
        if on {
            service.registerAndReturnError()
        } else {
            service.unregisterAndReturnError()
        }
    };
    done.map_err(|err| {
        anyhow!(
            "SMAppService refused, status {}: {}",
            status.0,
            err.localizedDescription()
        )
    })
}
