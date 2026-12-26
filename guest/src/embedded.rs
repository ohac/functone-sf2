// Replaced in the isolated Guest build directory by `functone-sf2 compile`.
pub const PCM_BITS: u8 = 16;
pub const PCM_SAMPLE_RATE: u32 = 48_000;
pub const PCM_FRAMES: u32 = 1;
pub const ROOT_KEY: f64 = 60.0;
pub const SCALE_TUNING: f64 = 100.0;
pub const TUNING_CENTS: f64 = 0.0;
pub const ATTENUATION: f64 = 1.0;
pub const VELOCITY_RANGE: [u8; 2] = [1, 127];
pub const KEY_RANGE: [u8; 2] = [0, 127];
pub const SAMPLE_MODE: u16 = 0;
pub const LOOP_RANGE: [u32; 2] = [0, 0];
pub const ENVELOPE_ENABLED: bool = false;
pub const ENVELOPE_SECONDS: [f64; 6] = [0.0; 6];
pub const MULTI_ZONE: bool = false;
pub static ZONES: &[crate::ZoneDescriptor] = &[];
pub static PCM: &[u8] = &[0, 0];
