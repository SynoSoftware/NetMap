//! The elevated collector as the scheduled task that Setup registers when the
//! person chooses it there, so a start shows no administrator prompt of its own.
use std::io;
use windows::{
    Win32::{
        Foundation::HANDLE,
        Security::{
            GetTokenInformation, TOKEN_ELEVATION_TYPE, TokenElevationType,
            TokenElevationTypeLimited,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance},
            RemoteDesktop::ProcessIdToSessionId,
            TaskScheduler::{ITaskService, TASK_RUN_USE_SESSION_ID, TaskScheduler},
            Threading::GetCurrentProcessId,
            Variant::VARIANT,
        },
    },
    core::{BSTR, Result},
};

/// The task's name in installer/netmap.iss.
const NAME: &str = "NetMap";

/// Starts the collector in this session. Worker-only: the service can wait.
pub(super) fn start() -> io::Result<()> {
    // The task runs the installed program, which speaks only to its own version.
    if crate::app::installation::program()?.is_none() || !administrator_filtered() {
        return Err(io::Error::from(io::ErrorKind::Unsupported));
    }
    let _apartment =
        crate::host::shell_apartment().map_err(|error| io::Error::other(error.to_string()))?;
    run().map_err(|error| io::Error::other(error.to_string()))
}

/// Whether Windows took administrator rights out of this sign-in. Only then does
/// the task have more rights than NetMap.
fn administrator_filtered() -> bool {
    let mut kind = TOKEN_ELEVATION_TYPE::default();
    let mut length = 0;
    // GetCurrentProcessToken, which the Windows headers define and the crate lacks.
    let token = HANDLE(-4isize as *mut _);
    // SAFETY: The pseudo token needs no close, and the output has the size that
    // this query writes.
    unsafe {
        GetTokenInformation(
            token,
            TokenElevationType,
            Some((&mut kind as *mut TOKEN_ELEVATION_TYPE).cast()),
            size_of::<TOKEN_ELEVATION_TYPE>() as u32,
            &mut length,
        )
    }
    .is_ok()
        && kind == TokenElevationTypeLimited
}

fn run() -> Result<()> {
    let nothing = VARIANT::default();
    let mut session = 0;
    // SAFETY: The caller's apartment outlives these interfaces, and every
    // argument outlives its call.
    unsafe {
        ProcessIdToSessionId(GetCurrentProcessId(), &mut session)?;
        let service: ITaskService = CoCreateInstance(&TaskScheduler, None, CLSCTX_INPROC_SERVER)?;
        service.Connect(&nothing, &nothing, &nothing, &nothing)?;
        service
            .GetFolder(&BSTR::from("\\"))?
            .GetTask(&BSTR::from(NAME))?
            .RunEx(
                &nothing,
                TASK_RUN_USE_SESSION_ID.0,
                session as i32,
                &BSTR::new(),
            )?;
    }
    Ok(())
}
