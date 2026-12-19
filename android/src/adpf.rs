//! Dynamic Android ADPF (`APerformanceHintManager`, API 31+) integration.
//!
//! Loads `APerformanceHint_*` symbols at runtime via `dlsym` so `libgrimlite_android.so` keeps
//! strict `minSdk = 26` compatibility and cleanly no-ops on Android 8-11 while keeping the
//! `Grimlite Engine` thread scheduled on performance cores on Android 12+.

#![cfg(target_os = "android")]

use std::ffi::{c_int, c_void};
use std::ptr::NonNull;
use std::sync::OnceLock;

#[repr(C)]
struct APerformanceHintManager {
    _private: [u8; 0],
}

#[repr(C)]
struct APerformanceHintSession {
    _private: [u8; 0],
}

type FnGetManager = unsafe extern "C" fn() -> *mut APerformanceHintManager;
type FnCreateSession = unsafe extern "C" fn(
    manager: *mut APerformanceHintManager,
    thread_ids: *const i32,
    size: usize,
    initial_target_work_duration_nanos: i64,
) -> *mut APerformanceHintSession;
type FnUpdateTarget =
    unsafe extern "C" fn(session: *mut APerformanceHintSession, target_nanos: i64) -> c_int;
type FnReportActual =
    unsafe extern "C" fn(session: *mut APerformanceHintSession, actual_nanos: i64) -> c_int;
type FnCloseSession = unsafe extern "C" fn(session: *mut APerformanceHintSession);

struct AdpfApi {
    get_manager: FnGetManager,
    create_session: FnCreateSession,
    update_target: FnUpdateTarget,
    report_actual: FnReportActual,
    close_session: FnCloseSession,
}

static ADPF_API: OnceLock<Option<AdpfApi>> = OnceLock::new();

fn load_adpf_api() -> Option<&'static AdpfApi> {
    ADPF_API
        .get_or_init(|| unsafe {
            let handle = libc::dlopen(
                c"libandroid.so".as_ptr(),
                libc::RTLD_NOW | libc::RTLD_LOCAL,
            );
            let sym = |name: &'static std::ffi::CStr| -> *mut c_void {
                let ptr = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
                if !ptr.is_null() {
                    ptr
                } else if !handle.is_null() {
                    libc::dlsym(handle, name.as_ptr())
                } else {
                    std::ptr::null_mut()
                }
            };

            let get_manager = sym(c"APerformanceHint_getManager");
            let create_session = sym(c"APerformanceHint_createSession");
            let update_target = sym(c"APerformanceHint_updateTargetWorkDuration");
            let report_actual = sym(c"APerformanceHint_reportActualWorkDuration");
            let close_session = sym(c"APerformanceHint_closeSession");

            if get_manager.is_null()
                || create_session.is_null()
                || update_target.is_null()
                || report_actual.is_null()
                || close_session.is_null()
            {
                return None;
            }

            Some(AdpfApi {
                get_manager: std::mem::transmute::<*mut c_void, FnGetManager>(get_manager),
                create_session: std::mem::transmute::<*mut c_void, FnCreateSession>(create_session),
                update_target: std::mem::transmute::<*mut c_void, FnUpdateTarget>(update_target),
                report_actual: std::mem::transmute::<*mut c_void, FnReportActual>(report_actual),
                close_session: std::mem::transmute::<*mut c_void, FnCloseSession>(close_session),
            })
        })
        .as_ref()
}

/// Active Android ADPF performance hint session for the engine thread.
pub struct AdpfSession {
    api: &'static AdpfApi,
    session: NonNull<APerformanceHintSession>,
    target_ns: i64,
}

impl AdpfSession {
    /// Creates an ADPF hint session for the current Linux thread (returns `None` on API < 31
    /// or devices whose Power HAL does not expose ADPF).
    pub fn for_current_thread(initial_target_ns: i64) -> Option<Self> {
        let api = load_adpf_api()?;
        let manager = unsafe { (api.get_manager)() };
        if manager.is_null() {
            return None;
        }
        let tid = unsafe { libc::syscall(libc::SYS_gettid) as i32 };
        if tid <= 0 {
            return None;
        }
        let target_ns = initial_target_ns.max(1_000_000);
        let session = unsafe { (api.create_session)(manager, &tid, 1, target_ns) };
        let session = NonNull::new(session)?;
        log::info!(
            "Android ADPF session active (tid={tid}, target={:.1} ms)",
            target_ns as f64 / 1_000_000.0
        );
        Some(Self {
            api,
            session,
            target_ns,
        })
    }

    pub fn update_target_ns(&mut self, new_target_ns: i64) {
        let clamped = new_target_ns.max(1_000_000);
        if (clamped - self.target_ns).abs() < 500_000 {
            return;
        }
        if unsafe { (self.api.update_target)(self.session.as_ptr(), clamped) } == 0 {
            self.target_ns = clamped;
        }
    }

    pub fn report_actual_work_ns(&self, actual_ns: i64) {
        let clamped = actual_ns.max(100_000);
        unsafe {
            let _ = (self.api.report_actual)(self.session.as_ptr(), clamped);
        }
    }
}

impl Drop for AdpfSession {
    fn drop(&mut self) {
        unsafe {
            (self.api.close_session)(self.session.as_ptr());
        }
    }
}
