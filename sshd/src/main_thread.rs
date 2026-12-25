//! Toolbox calls. The server's `main` is in a preemptive task (the SDK's docs/posix.md, "Multitasking"), and those must not call
//! the Toolbox.
#![cfg(target_os = "macosclassic")]

/// Runs `work` on the program's main thread. While it runs, no other program does, unless it makes a call that lets one.
pub fn on_main_thread<R>(work: impl FnOnce() -> R) -> R {
    use std::ffi::c_void;
    struct Call<F, R>(Option<F>, Option<R>);
    extern "C" fn run<F: FnOnce() -> R, R>(call: *mut c_void) {
        // SAFETY: the `Call` below, which waits for this.
        let call = unsafe { &mut *call.cast::<Call<F, R>>() };
        call.1 = call.0.take().map(|work| work());
    }
    fn start<F: FnOnce() -> R, R>(call: &mut Call<F, R>) {
        unsafe extern "C" {
            fn __mac_blue_call(work: extern "C" fn(*mut c_void), argument: *mut c_void);
        }
        // SAFETY: it comes back when `run` is done.
        unsafe { __mac_blue_call(run::<F, R>, std::ptr::from_mut(call).cast()) }
    }
    let mut call = Call(Some(work), None);
    start(&mut call);
    call.1.expect("the main thread did it")
}
