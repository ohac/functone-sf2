#![deny(unsafe_code)]

use core::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use functone_plugin_api::{
    ABI_VERSION_V1, CREATE_REQUEST_V1_BYTES, CreateRequestV1, DESTROY_REQUEST_V1_BYTES,
    DestroyRequestV1, MAX_PROCESS_BLOCK_FRAMES, PROCESS_REQUEST_V1_BYTES, ProcessRequestV1,
    StatusV1,
};
use functone_plugin_sdk::quantize_q4_28;

mod embedded;

const MEMORY_BYTES: usize = 128 * 1024;
const ALLOCATION_COUNT: usize = 16;
const ALLOC_START: u32 = 4096;

#[repr(align(16))]
struct GuestMemoryBytes([AtomicU8; MEMORY_BYTES]);

static MEMORY: GuestMemoryBytes = GuestMemoryBytes([const { AtomicU8::new(0) }; MEMORY_BYTES]);
static NEXT: AtomicU32 = AtomicU32::new(ALLOC_START);
static DEPTH: AtomicU32 = AtomicU32::new(0);
static ACTIVE: AtomicU32 = AtomicU32::new(0);
static HANDLE: AtomicU32 = AtomicU32::new(1);
static PREVIOUS: [AtomicU32; ALLOCATION_COUNT] =
    [const { AtomicU32::new(0) }; ALLOCATION_COUNT];
static POINTER: [AtomicU32; ALLOCATION_COUNT] =
    [const { AtomicU32::new(0) }; ALLOCATION_COUNT];
static SIZE: [AtomicU32; ALLOCATION_COUNT] =
    [const { AtomicU32::new(0) }; ALLOCATION_COUNT];
static ALIGN: [AtomicU32; ALLOCATION_COUNT] =
    [const { AtomicU32::new(0) }; ALLOCATION_COUNT];

#[allow(unsafe_code)] // ABI symbol export; the function body remains safe Rust.
#[no_mangle]
pub extern "C" fn functone_abi_version() -> u32 {
    ABI_VERSION_V1
}

#[allow(unsafe_code)] // ABI symbol export; the function body remains safe Rust.
#[no_mangle]
pub extern "C" fn functone_alloc(size: u32, align: u32) -> u32 {
    if size == 0 || align == 0 || !align.is_power_of_two() || align > 64 {
        return 0;
    }
    let depth = DEPTH.load(Ordering::Relaxed) as usize;
    if depth >= ALLOCATION_COUNT {
        return 0;
    }
    let base = memory_base();
    let mut old = NEXT.load(Ordering::Relaxed);
    loop {
        let Some(aligned) = old.checked_add(align - 1).map(|x| x & !(align - 1)) else {
            return 0;
        };
        let Some(end) = aligned.checked_add(size) else {
            return 0;
        };
        if end as usize > MEMORY_BYTES {
            return 0;
        }
        let Some(pointer) = base.checked_add(aligned) else {
            return 0;
        };
        match NEXT.compare_exchange_weak(old, end, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => {
                PREVIOUS[depth].store(old, Ordering::Relaxed);
                POINTER[depth].store(pointer, Ordering::Relaxed);
                SIZE[depth].store(size, Ordering::Relaxed);
                ALIGN[depth].store(align, Ordering::Relaxed);
                DEPTH.store((depth + 1) as u32, Ordering::Relaxed);
                return pointer;
            }
            Err(now) => old = now,
        }
    }
}

#[allow(unsafe_code)] // ABI symbol export; the function body remains safe Rust.
#[no_mangle]
pub extern "C" fn functone_dealloc(ptr: u32, size: u32, align: u32) -> u32 {
    if align == 0 || !align.is_power_of_two() || ptr % align != 0 || !range_ok(ptr, size) {
        return StatusV1::InvalidBuffer as u32;
    }
    let depth = DEPTH.load(Ordering::Relaxed) as usize;
    if depth == 0 {
        return StatusV1::InvalidBuffer as u32;
    }
    let index = depth - 1;
    if POINTER[index].load(Ordering::Relaxed) != ptr
        || SIZE[index].load(Ordering::Relaxed) != size
        || ALIGN[index].load(Ordering::Relaxed) != align
    {
        return StatusV1::InvalidBuffer as u32;
    }
    NEXT.store(PREVIOUS[index].load(Ordering::Relaxed), Ordering::Relaxed);
    DEPTH.store(index as u32, Ordering::Relaxed);
    StatusV1::Ok as u32
}

#[allow(unsafe_code)] // ABI symbol export; the function body remains safe Rust.
#[no_mangle]
pub extern "C" fn functone_create(ptr: u32, len: u32) -> u32 {
    if len as usize != CREATE_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return 0;
    }
    let mut bytes = [0_u8; CREATE_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut bytes) {
        return 0;
    }
    let Ok(request) = CreateRequestV1::decode(&bytes) else {
        return 0;
    };
    let context = request.context;
    if request.parameter_count != 0
        || request.parameter_ptr != 0
        || context.sample_rate == 0
        || context.channel_count != 1
        || !context.frequency_hz.is_finite()
        || context.frequency_hz <= 0.0
        || !context.velocity.is_finite()
        || !(0.0..=1.0).contains(&context.velocity)
    {
        return 0;
    }
    let handle = HANDLE.fetch_add(1, Ordering::Relaxed).max(1);
    ACTIVE.store(handle, Ordering::Relaxed);
    handle
}

#[allow(unsafe_code)] // ABI symbol export; the function body remains safe Rust.
#[no_mangle]
pub extern "C" fn functone_process(ptr: u32, len: u32) -> u32 {
    if len as usize != PROCESS_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return StatusV1::InvalidRequest as u32;
    }
    let mut bytes = [0_u8; PROCESS_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut bytes) {
        return StatusV1::InvalidRequest as u32;
    }
    let Ok(request) = ProcessRequestV1::decode(&bytes) else {
        return StatusV1::InvalidRequest as u32;
    };
    if request.handle == 0
        || request.handle != ACTIVE.load(Ordering::Relaxed)
        || request.frame_count == 0
        || request.frame_count > MAX_PROCESS_BLOCK_FRAMES
        || request.input_len_bytes != 0
        || request.parameter_count != 0
        || request.parameter_ptr != 0
    {
        return StatusV1::InvalidRequest as u32;
    }
    let Some(output_bytes) = request.frame_count.checked_mul(4) else {
        return StatusV1::InvalidBuffer as u32;
    };
    if output_bytes != request.output_len_bytes
        || request.output_ptr % 4 != 0
        || !range_ok(request.output_ptr, output_bytes)
    {
        return StatusV1::InvalidBuffer as u32;
    }
    let Some(increment) = playback_increment(request.context.frequency_hz, request.context.sample_rate)
    else {
        return StatusV1::InvalidRequest as u32;
    };
    let velocity = request.context.velocity;
    let velocity_note = (velocity * 127.0).round_ties_even() as i16;
    let note_key = 69.0 + 12.0 * (request.context.frequency_hz / 440.0).log2();
    if !note_key.is_finite() {
        return StatusV1::InvalidRequest as u32;
    }
    let key_note = note_key.round_ties_even() as i16;
    let in_zone = velocity_note >= i16::from(embedded::VELOCITY_RANGE[0])
        && velocity_note <= i16::from(embedded::VELOCITY_RANGE[1])
        && key_note >= i16::from(embedded::KEY_RANGE[0])
        && key_note <= i16::from(embedded::KEY_RANGE[1]);
    let gain = if in_zone { velocity * embedded::ATTENUATION } else { 0.0 };
    for frame in 0..request.frame_count {
        let absolute = u128::from(request.start_frame) + u128::from(frame);
        if absolute > u128::from(u64::MAX) {
            return StatusV1::InvalidRequest as u32;
        }
        let position = playback_position(
            absolute,
            request.context.gate_frames,
            increment,
            embedded::SAMPLE_MODE,
            embedded::LOOP_RANGE,
        );
        let index = position.and_then(|value| {
            (value >> 32 < u128::from(embedded::PCM_FRAMES)).then_some(value >> 32)
        });
        let env = if embedded::ENVELOPE_ENABLED {
            envelope_gain(
                absolute as u64,
                request.context.gate_frames,
                request.context.sample_rate,
                embedded::ENVELOPE_SECONDS,
            )
        } else {
            1.0
        };
        let sample = if index.is_none() || gain == 0.0 || env == 0.0 {
            0
        } else {
            let position = position.expect("checked position is present");
            let index = index.expect("checked sample index is present") as u64;
            let next = next_sample_index(
                index,
                absolute as u64,
                request.context.gate_frames,
                embedded::SAMPLE_MODE,
                embedded::LOOP_RANGE,
                embedded::PCM_FRAMES,
            );
            let fraction = position as u32;
            let a = i128::from(read_pcm(index as usize));
            let b = i128::from(read_pcm(next as usize));
            let numerator = a * (i128::from(u32::MAX) + 1 - i128::from(fraction))
                + b * i128::from(fraction);
            let interpolated = divide_ties_even(numerator, 1_i128 << 32);
            let linear = (interpolated as f64) / 268_435_456.0 * gain * env;
            match quantize_q4_28(linear) {
                Ok(value) => value,
                Err(_) => return StatusV1::PluginError as u32,
            }
        };
        if !write_i32(request.output_ptr + frame * 4, sample) {
            return StatusV1::InvalidBuffer as u32;
        }
    }
    StatusV1::Ok as u32
}

fn playback_position(
    absolute: u128,
    gate_frames: u64,
    increment: u64,
    mode: u16,
    loop_range: [u32; 2],
) -> Option<u128> {
    let raw = absolute.checked_mul(u128::from(increment))?;
    if mode == 0 {
        return Some(raw);
    }
    let loop_start = u128::from(loop_range[0]) << 32;
    let loop_end = u128::from(loop_range[1]) << 32;
    let length = loop_end.checked_sub(loop_start)?;
    if length == 0 {
        return None;
    }
    if mode == 1 || absolute < u128::from(gate_frames) {
        return Some(if raw >= loop_end {
            loop_start + (raw - loop_start) % length
        } else {
            raw
        });
    }
    let gate_position = u128::from(gate_frames).checked_mul(u128::from(increment))?;
    let release_start = if gate_position >= loop_end {
        loop_start + (gate_position - loop_start) % length
    } else {
        gate_position
    };
    release_start.checked_add(
        (absolute - u128::from(gate_frames)).checked_mul(u128::from(increment))?,
    )
}

fn next_sample_index(
    index: u64,
    frame: u64,
    gate_frames: u64,
    mode: u16,
    loop_range: [u32; 2],
    pcm_frames: u32,
) -> u64 {
    let next = index.saturating_add(1);
    if mode != 0 {
        let loop_start = u64::from(loop_range[0]);
        let loop_end = u64::from(loop_range[1]);
        if next >= loop_end {
            if mode == 1 || frame < gate_frames {
                return loop_start;
            }
        }
    }
    next.min(u64::from(pcm_frames).saturating_sub(1))
}

fn envelope_gain(frame: u64, gate_frames: u64, sample_rate: u32, envelope: [f64; 6]) -> f64 {
    let [delay, attack, hold, decay, sustain_cb, release] = envelope;
    let t = frame as f64 / f64::from(sample_rate);
    let sustain = 10.0_f64.powf(-sustain_cb / 200.0);
    let level_at = |time: f64| {
        if time < delay {
            0.0
        } else if attack > 0.0 && time < delay + attack {
            ((time - delay) / attack).clamp(0.0, 1.0)
        } else if time < delay + attack + hold {
            1.0
        } else if decay > 0.0 && time < delay + attack + hold + decay {
            1.0 - (1.0 - sustain)
                * ((time - delay - attack - hold) / decay).clamp(0.0, 1.0)
        } else {
            sustain
        }
    };
    let gate_time = gate_frames as f64 / f64::from(sample_rate);
    if frame < gate_frames {
        level_at(t)
    } else if release > 0.0 {
        level_at(gate_time) * (1.0 - (t - gate_time) / release).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[allow(unsafe_code)] // ABI symbol export; the function body remains safe Rust.
#[no_mangle]
pub extern "C" fn functone_destroy(ptr: u32, len: u32) -> u32 {
    if len as usize != DESTROY_REQUEST_V1_BYTES || !range_ok(ptr, len) {
        return StatusV1::InvalidRequest as u32;
    }
    let mut bytes = [0_u8; DESTROY_REQUEST_V1_BYTES];
    if !read_span(ptr, &mut bytes) {
        return StatusV1::InvalidRequest as u32;
    }
    let Ok(request) = DestroyRequestV1::decode(&bytes) else {
        return StatusV1::InvalidRequest as u32;
    };
    if request.handle == 0 || request.handle != ACTIVE.load(Ordering::Relaxed) {
        return StatusV1::InvalidHandle as u32;
    }
    ACTIVE.store(0, Ordering::Relaxed);
    StatusV1::Ok as u32
}

fn playback_increment(frequency_hz: f64, output_rate: u32) -> Option<u64> {
    if !frequency_hz.is_finite() || frequency_hz <= 0.0 || output_rate == 0 {
        return None;
    }
    let root_frequency = 440.0 * 2.0_f64.powf((embedded::ROOT_KEY - 69.0) / 12.0);
    let semitones = 12.0 * (frequency_hz / root_frequency).log2();
    let scale = 2.0_f64.powf(semitones * embedded::SCALE_TUNING / 1200.0);
    let tuning = 2.0_f64.powf(embedded::TUNING_CENTS / 1200.0);
    let ratio = f64::from(embedded::PCM_SAMPLE_RATE) / f64::from(output_rate) * scale * tuning;
    let fixed = (ratio * 4_294_967_296.0).round_ties_even();
    if !fixed.is_finite() || fixed < 1.0 || fixed > u64::MAX as f64 {
        return None;
    }
    Some(fixed as u64)
}

fn read_pcm(frame: usize) -> i32 {
    let at = frame * usize::from(embedded::PCM_BITS / 8);
    if embedded::PCM_BITS == 16 {
        let bits = u16::from_le_bytes([embedded::PCM[at], embedded::PCM[at + 1]]);
        i32::from(bits as i16) << 13
    } else {
        let bits = u32::from(embedded::PCM[at])
            | (u32::from(embedded::PCM[at + 1]) << 8)
            | (u32::from(embedded::PCM[at + 2]) << 16);
        let signed = ((bits << 8) as i32) >> 8;
        signed << 5
    }
}

fn divide_ties_even(numerator: i128, denominator: i128) -> i128 {
    let quotient = numerator / denominator;
    let remainder = (numerator % denominator).abs();
    match (remainder * 2).cmp(&denominator) {
        core::cmp::Ordering::Less => quotient,
        core::cmp::Ordering::Greater => quotient + numerator.signum(),
        core::cmp::Ordering::Equal if quotient & 1 == 0 => quotient,
        core::cmp::Ordering::Equal => quotient + numerator.signum(),
    }
}

fn memory_base() -> u32 {
    core::ptr::addr_of!(MEMORY) as usize as u32
}

fn range_ok(ptr: u32, len: u32) -> bool {
    let Some(end) = ptr.checked_add(len) else {
        return false;
    };
    let base = memory_base();
    let Some(memory_end) = base.checked_add(MEMORY_BYTES as u32) else {
        return false;
    };
    ptr >= base && end <= memory_end
}

fn read_span(ptr: u32, output: &mut [u8]) -> bool {
    let Ok(len) = u32::try_from(output.len()) else {
        return false;
    };
    if !range_ok(ptr, len) {
        return false;
    }
    for (index, byte) in output.iter_mut().enumerate() {
        *byte = read_byte(ptr + index as u32);
    }
    true
}

fn read_byte(ptr: u32) -> u8 {
    MEMORY.0[(ptr - memory_base()) as usize].load(Ordering::Relaxed)
}

fn write_i32(ptr: u32, value: i32) -> bool {
    if ptr % 4 != 0 || !range_ok(ptr, 4) {
        return false;
    }
    for (index, byte) in value.to_le_bytes().into_iter().enumerate() {
        MEMORY.0[(ptr - memory_base()) as usize + index].store(byte, Ordering::Relaxed);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{envelope_gain, next_sample_index, playback_position};

    #[test]
    fn continuous_loop_wraps_without_block_state() {
        let one = 1_u64 << 32;
        assert_eq!(playback_position(4, 20, one, 1, [2, 5]), Some(4_u128 << 32));
        assert_eq!(playback_position(5, 20, one, 1, [2, 5]), Some(2_u128 << 32));
        assert_eq!(playback_position(8, 20, one, 1, [2, 5]), Some(2_u128 << 32));
        assert_eq!(next_sample_index(4, 4, 20, 1, [2, 5], 12), 2);
    }

    #[test]
    fn loop_until_release_exits_on_gate_boundary() {
        let one = 1_u64 << 32;
        assert_eq!(playback_position(4, 5, one, 3, [2, 5]), Some(4_u128 << 32));
        assert_eq!(playback_position(5, 5, one, 3, [2, 5]), Some(2_u128 << 32));
        assert_eq!(playback_position(6, 5, one, 3, [2, 5]), Some(3_u128 << 32));
        assert_eq!(playback_position(8, 5, one, 3, [2, 5]), Some(5_u128 << 32));
        assert_eq!(next_sample_index(4, 5, 5, 3, [2, 5], 12), 5);
    }

    #[test]
    fn volume_envelope_applies_linear_stages_and_gate_release() {
        let settings = [0.0, 2.0, 0.0, 2.0, 200.0, 2.0];
        assert_eq!(envelope_gain(0, 4, 1, settings), 0.0);
        assert_eq!(envelope_gain(2, 4, 1, settings), 1.0);
        assert!((envelope_gain(4, 4, 1, settings) - 0.1).abs() < 1e-12);
        assert!((envelope_gain(5, 4, 1, settings) - 0.05).abs() < 1e-12);
        assert_eq!(envelope_gain(6, 4, 1, settings), 0.0);
    }
}
