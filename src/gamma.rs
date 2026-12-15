use crate::win::*;

pub const N: usize = 15;
pub type Vals = [f64; N];

fn clamp(x: f64) -> f64 {
    x.clamp(0.0, 1.0)
}

/// v: 0 Bright 1 Contrast 2 Exposure 3 Gamma 4 Shadows 5 Highlights 6 Blacks 7 Whites 8 Temp 9 Tint 10 R 11 G 12 B 13 DarkLift 14 Vibrance (applied by the driver, not the curve)
pub fn map(x: f64, v: &Vals, ch: usize) -> f64 {
    let mut x = x * 2f64.powf(v[2] * 2.0);
    let k = 1000f64.powf(v[13].abs()) - 1.0; // log curve: lifts near-black hard, keeps true black at 0
    if k > 1e-6 {
        x = if v[13] > 0.0 { (1.0 + k * clamp(x)).ln() / (1.0 + k).ln() } else { ((clamp(x) * (1.0 + k).ln()).exp() - 1.0) / k };
    }
    let (lo, hi) = (v[6] * 0.15, 1.0 + v[7] * 0.25);
    x = clamp(lo + x * (hi - lo));
    let s = if v[4] > 0.0 { v[4] * 0.4 } else { v[4] * 0.14 };
    let h = if v[5] > 0.0 { v[5] * 0.14 } else { v[5] * 0.4 };
    x += s * 6.75 * x * (1.0 - x) * (1.0 - x) + h * 6.75 * x * x * (1.0 - x);
    x = (x - 0.5) * 2f64.powf(v[1]) + 0.5;
    x += v[0] * 0.3;
    x = clamp(x).powf(2f64.powf(-v[3] * 1.5));
    let gain = match ch {
        0 => 1.0 + v[10] * 0.5 + v[8] * 0.2,
        1 => 1.0 + v[11] * 0.5 - v[9] * 0.2,
        _ => 1.0 + v[12] * 0.5 - v[8] * 0.2,
    };
    clamp(x * gain)
}

fn ramp(v: &Vals) -> [u16; 768] {
    let mut ramp = [0u16; 768];
    for ch in 0..3 {
        for i in 0..256 {
            ramp[ch * 256 + i] = (map(i as f64 / 255.0, v, ch) * 65535.0).round() as u16;
        }
    }
    ramp
}

/// Runs `f` on a device context for every attached display and counts the ones where it returns true.
fn each_display(mut f: impl FnMut(HANDLE) -> bool) -> (usize, usize) {
    let (mut ok, mut total) = (0, 0);
    let mut i = 0;
    loop {
        let mut dd: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        dd.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut dd, 0) } == 0 {
            break;
        }
        i += 1;
        if dd.StateFlags & 1 == 0 {
            continue; // not attached to the desktop
        }
        total += 1;
        unsafe {
            let dc = CreateDCW(std::ptr::null(), dd.DeviceName.as_ptr(), std::ptr::null(), std::ptr::null());
            if dc.is_null() {
                continue;
            }
            if f(dc) {
                ok += 1;
            }
            DeleteDC(dc);
        }
    }
    (ok, total)
}

/// Sets the ramp on every attached display. Returns (displays set, displays attached).
pub fn apply(v: &Vals) -> (usize, usize) {
    let ramp = ramp(v);
    each_display(|dc| unsafe { SetDeviceGammaRamp(dc, ramp.as_ptr() as *const _) != 0 })
}

/// True when any display's ramp no longer matches `v`. Drivers round, so small differences don't count.
pub fn drifted(v: &Vals) -> bool {
    let want = ramp(v);
    let (same, total) = each_display(|dc| {
        let mut got = [0u16; 768];
        unsafe { GetDeviceGammaRamp(dc, got.as_mut_ptr() as *mut _) != 0 && got.iter().zip(&want).all(|(a, b)| a.abs_diff(*b) <= 700) }
    });
    same < total
}

// ponytail: restores a linear ramp, not an ICC-calibrated one; signing out restores calibration if you use one
pub fn restore() {
    apply(&[0.0; N]);
}

const ICM: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\ICM";

pub fn unlocked() -> bool {
    reg_dword(HKLM, ICM, "GdiIcmGammaRange") == Some(256)
}

/// Runs in the elevated helper process.
pub fn unlock() -> bool {
    set_reg_dword(HKLM, ICM, "GdiIcmGammaRange", 256)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_and_lift() {
        let zero = [0.0; N];
        for i in 0..=10 {
            let x = i as f64 / 10.0;
            assert!((map(x, &zero, 1) - x).abs() < 1e-9);
        }
        let mut lift = zero;
        lift[13] = 0.75;
        assert_eq!(map(0.0, &lift, 0), 0.0);
        assert!(map(0.05, &lift, 0) > 0.3);
    }
}
