//! The few things we ask Windows directly.
use std::ffi::c_void;

#[link(name = "user32")]
unsafe extern "system" {
    fn SystemParametersInfoW(action: u32, param: u32, data: *mut c_void, flags: u32) -> i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(out: *mut [u16; 8]);
}

/// "Animation effects" is off in Windows settings.
pub fn wants_stillness() -> bool {
    const GET_CLIENT_AREA_ANIMATION: u32 = 0x1042;
    let mut on = 1i32;
    let ok = unsafe { SystemParametersInfoW(GET_CLIENT_AREA_ANIMATION, 0, (&raw mut on).cast(), 0) };
    ok != 0 && on == 0
}

/// "23 December 2026", by the clock on the wall.
pub fn today() -> String {
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
        "November", "December",
    ];
    // Year, month, day of the week, day, then the time.
    let mut t = [0u16; 8];
    unsafe { GetLocalTime(&mut t) };
    format!("{} {} {}", t[3], MONTHS[(t[1] as usize).clamp(1, 12) - 1], t[0])
}
