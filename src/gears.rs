//! Machine gears exposed for authoring and compatibility review.
//! Larger/nonstandard numbers may remain in imported or legacy geometry only.
pub const STANDARD_GEARS: &[u32] = &[32, 64, 72, 77, 80, 84, 88, 96, 120, 360];
pub const MAX_AUTHORING_GEAR: u32 = 360;
pub fn is_supported(gear: u32) -> bool {
    gear <= MAX_AUTHORING_GEAR && STANDARD_GEARS.contains(&gear)
}
pub fn validate(gear: u32) -> Result<(), String> {
    if is_supported(gear) {
        Ok(())
    } else {
        Err("Choose a standard gear: 32, 64, 72, 77, 80, 84, 88, 96, 120 or 360. Authoring gears are capped at 360 teeth.".into())
    }
}
