//! Which finished subagents stay loaded: those whose chat is open or that
//! still hold something only the live agent has. The rest leave memory as soon
//! as they are done, and a message brings them back.

use super::BrowserBackend;
use dsh_boot_app_boot::units::u093a::subagent_service::ChildResidency;
use dsh_core::ids::SessionId;
use dsh_core_agent::Agent;
use dsh_prelude::async_trait;
use std::sync::{Arc, Weak};

struct OpenChats(Weak<BrowserBackend>);

#[async_trait]
impl ChildResidency for OpenChats {
    fn keeps(&self, child: &Agent) -> bool {
        self.0.upgrade().is_none_or(|backend| {
            backend.chat_residency.followed(child.id().as_str()) || backend.holds_live_state(child)
        })
    }

    async fn unloading(&self, child: &SessionId) {
        let Some(plugins) = self
            .0
            .upgrade()
            .and_then(|backend| backend.plugin_projections.clone())
        else {
            return;
        };
        plugins.keep_closing([child.as_str()]).await;
    }

    fn unloaded(&self, child: &SessionId) {
        if let Some(backend) = self.0.upgrade() {
            let mut forwarded = backend.session_event_objects.lock().expect("poisoned");
            forwarded.remove(child.as_str());
        }
    }

    fn short_of_memory(&self) -> bool {
        // Other programs must not decide how many subagents a test sees.
        !cfg!(test) && Memory::now().is_some_and(|memory| memory.is_short())
    }
}

/// `DISPATCH_MEMORYPRESSURE_WARN`: macOS compresses memory and moves it to the disk.
const WARNING: i32 = 2;
/// `DISPATCH_MEMORYPRESSURE_CRITICAL`: macOS begins to end processes.
const CRITICAL: i32 = 4;
/// The part of the computer's memory that DSH has for itself during a warning.
const OWN_PART: u64 = 8;

struct Memory {
    /// How short macOS says it is.
    pressure: i32,
    /// What this process takes, in bytes.
    own: u64,
    /// What the computer has, in bytes.
    all: u64,
}

impl Memory {
    /// A warning that other programs cause does not hold subagents back.
    fn is_short(&self) -> bool {
        self.pressure >= CRITICAL || self.pressure >= WARNING && self.own > self.all / OWN_PART
    }

    #[cfg(target_os = "macos")]
    fn now() -> Option<Self> {
        Some(Self {
            pressure: system_value(c"kern.memorystatus_vm_pressure_level")?,
            own: own_footprint()?,
            all: system_value(c"hw.memsize")?,
        })
    }

    #[cfg(not(target_os = "macos"))]
    fn now() -> Option<Self> {
        None
    }
}

/// The number the system keeps under `name`, whose type must be `T`.
#[cfg(target_os = "macos")]
fn system_value<T: Default>(name: &std::ffi::CStr) -> Option<T> {
    let mut value = T::default();
    let mut size = std::mem::size_of::<T>();
    // SAFETY: `value` and `size` are valid places for the answer and its
    // length, and the system writes no more than `size` bytes.
    let answered = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            (&raw mut value).cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (answered == 0 && size == std::mem::size_of::<T>()).then_some(value)
}

/// What Activity Monitor shows as the memory of this process.
#[cfg(target_os = "macos")]
fn own_footprint() -> Option<u64> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v0>::zeroed();
    // SAFETY: the buffer has the type that the flavor names.
    let answered = unsafe {
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V0,
            usage.as_mut_ptr().cast(),
        )
    };
    // SAFETY: every bit pattern is a valid value, and the system filled it in.
    (answered == 0).then(|| unsafe { usage.assume_init() }.ri_phys_footprint)
}

pub(super) fn install(backend: &Arc<BrowserBackend>) {
    if let Some(service) = backend.settings.subagents() {
        service.bind_residency(Box::new(OpenChats(Arc::downgrade(backend))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_warning_that_other_programs_cause_holds_no_subagent_back() {
        let short = |pressure, own| {
            let all = 16;
            Memory { pressure, own, all }.is_short()
        };
        assert!(!short(1, 9));
        assert!(!short(WARNING, 2));
        assert!(short(WARNING, 3));
        assert!(short(CRITICAL, 0));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn macos_says_how_much_memory_there_is() {
        let memory = Memory::now().unwrap();
        assert!(matches!(memory.pressure, 1 | WARNING | CRITICAL));
        assert!(memory.own > 1 << 20 && memory.own < memory.all);
    }
}
