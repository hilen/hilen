use std::sync::{
    OnceLock,
    atomic::{AtomicU32, Ordering},
};

use wgpu::{
    Adapter, Backend, Device, Features, TextureFormat, TextureFormatFeatureFlags, TextureFormatFeatures,
};

use crate::{
    image::Texture,
    pipelines::Pipelines,
    text::TextBrushes,
    ui::{damage, ui_drawer},
    window::{AppHandler, request_frame, surface_texture_format},
};

static BACKEND: OnceLock<Backend> = OnceLock::new();
/// Whether the GPU is Apple's, see `hides_covered_pixels`.
static APPLE_GPU: OnceLock<bool> = OnceLock::new();

/// The PCI vendor id wgpu reports for an Apple GPU.
const APPLE_VENDOR: u32 = 0x106b;

/// Tells what GPU the window got, before the first frame.
pub(crate) fn set_adapter(info: &wgpu::AdapterInfo) {
    set_backend(info.backend);
    APPLE_GPU.get_or_init(|| info.vendor == APPLE_VENDOR || info.name.contains("Apple"));
}

/// Whether the GPU shades only the nearest surface of a pixel whatever the
/// order of the draws, Apple's hidden surface removal. A near to far order
/// of the cut out batches gave nothing on an M1 Pro on 2026-10-30, so it
/// is skipped there. Any other GPU, an Intel Mac on Metal too, gains from it.
#[cfg_attr(not(feature = "scene"), allow(dead_code))]
pub(crate) fn hides_covered_pixels() -> bool {
    APPLE_GPU.get().copied().unwrap_or(false)
}

/// The backend of the adapter the window got. Has to be told before the
/// first pipeline asks for the sample count.
fn set_backend(backend: Backend) {
    BACKEND.get_or_init(|| backend);
}

/// The graphics backend of the window, `None` before the first frame.
#[cfg(feature = "inspect")]
pub(crate) fn graphics_backend() -> Option<Backend> {
    BACKEND.get().copied()
}

/// 0 until the first read or `set_msaa_sample_count` decides it.
static COUNT: AtomicU32 = AtomicU32::new(0);

/// The counts of `msaa_sample_counts`, told once the window has its device.
static DEVICE_COUNTS: OnceLock<Vec<u32>> = OnceLock::new();

/// The counts the WebGPU spec gives the formats of the frame on every device.
const SPEC_COUNTS: [u32; 2] = [1, 4];

/// Tells which counts the device of the window draws, before the first
/// pipeline is built. A count asked for before, by the app or by
/// `HILEN_MSAA`, that the device cannot draw goes down to one it can.
pub(crate) fn set_device(adapter: &Adapter, device: &Device) {
    let features = |format| format_features(adapter, device, format);
    let color = features(surface_texture_format());
    let depth = features(Texture::DEPTH_FORMAT);
    let counts = drawable_counts(color.flags, depth.flags);
    log::info!("sample counts of this device: {counts:?}");

    let asked = COUNT.load(Ordering::Relaxed);
    if asked != 0 {
        COUNT.store(fitting_count(asked, &counts), Ordering::Relaxed);
    }
    DEVICE_COUNTS.get_or_init(|| counts);
}

/// The features wgpu checks a pass against. Those of the GPU itself only
/// with `TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES`, see `request_device`.
fn format_features(adapter: &Adapter, device: &Device, format: TextureFormat) -> TextureFormatFeatures {
    if device.features().contains(Features::TEXTURE_ADAPTER_SPECIFIC_FORMAT_FEATURES) {
        adapter.get_texture_format_features(format)
    } else {
        format.guaranteed_format_features(device.features())
    }
}

/// The counts of 1, 2 and 4 that a frame with this color and depth draws.
/// Several samples need both formats to take them and the color to resolve.
fn drawable_counts(color: TextureFormatFeatureFlags, depth: TextureFormatFeatureFlags) -> Vec<u32> {
    let resolves = color.contains(TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
    [1, 2, 4]
        .into_iter()
        .filter(|&count| {
            count == 1
                || (resolves && color.sample_count_supported(count) && depth.sample_count_supported(count))
        })
        .collect()
}

/// The highest of `counts` that is not above `asked`, with a warning when
/// it is not `asked`. 1 is in every list.
fn fitting_count(asked: u32, counts: &[u32]) -> u32 {
    let count = counts.iter().copied().filter(|&count| count <= asked).max().unwrap_or(1);
    if count != asked {
        log::warn!("This device cannot draw {asked} samples per pixel, only {counts:?}, so it draws {count}");
    }
    count
}

/// The sample counts this device draws, of 1, 2 and 4. Every device draws
/// 1 and 4, and before the window has its device the list is those 2. A
/// setting of the app offers these, see `set_msaa_sample_count`.
pub fn msaa_sample_counts() -> Vec<u32> {
    DEVICE_COUNTS.get().cloned().unwrap_or_else(|| SPEC_COUNTS.to_vec())
}

/// Samples per pixel of the frame's render pass. 4 anti-aliases the
/// triangulated geometry the SDF pipelines cannot smooth, vector paths,
/// polygons and sprite cutouts. Every pipeline drawing into the pass
/// and the pass attachments must agree on this count.
///
/// An app picks it with `set_msaa_sample_count`. Until it does, the
/// count is the default of the device, or `HILEN_MSAA=1`, the A/B lever
/// for benchmarks. A page has no env vars, there it is `hilen_msaa=1` in
/// the page query.
pub fn msaa_sample_count() -> u32 {
    let count = COUNT.load(Ordering::Relaxed);
    if count != 0 {
        return count;
    }

    #[cfg(target_arch = "wasm32")]
    let value = crate::web::query_param("hilen_msaa");
    #[cfg(not(target_arch = "wasm32"))]
    let value = std::env::var("HILEN_MSAA").ok();

    let default = default_sample_count(
        BACKEND.get().copied(),
        cfg!(target_arch = "wasm32"),
        cfg!(target_os = "ios"),
    );

    let count = fitting_count(asked_count(value.as_deref(), default), &msaa_sample_counts());
    COUNT.store(count, Ordering::Relaxed);
    count
}

/// The count `value` asks for, or `default` when it asks for none or for
/// one that does not exist. The value of a page comes from its address,
/// which anyone can write into a link, so a bad one must not stop the page.
fn asked_count(value: Option<&str>, default: u32) -> u32 {
    let Some(value) = value else {
        return default;
    };
    if let Ok(count @ (1 | 2 | 4)) = value.parse() {
        count
    } else {
        log::warn!("The sample count {value:?} is not 1, 2 or 4, the default {default} stays");
        default
    }
}

/// Sets the samples per pixel, 1, 2 or 4, the smoothing of edges that a
/// game calls MSAA. 1 is about half the GPU work of 4 for every frame.
/// Rects, text and images look the same with 1, only vector paths,
/// polygons and sprite cutouts get rougher edges.
///
/// A count the device cannot draw, one not in `msaa_sample_counts`, goes
/// down to the highest one it can, with a warning in the log.
///
/// Before the window is up this is the count everything is first built
/// for. In a running app everything built for the old count is dropped
/// and made again for the new one, and the next frame is drawn whole.
/// Call it on the main thread and not from inside a draw, like the
/// `draw` of a `DrawsItself` view.
///
/// A pipeline of an app's own, or a `ShaderLab` view, is not made again
/// by this. It has to be built after the call.
pub fn set_msaa_sample_count(count: u32) {
    assert!(
        matches!(count, 1 | 2 | 4),
        "The sample count must be 1, 2 or 4, got {count}"
    );

    let count = match DEVICE_COUNTS.get() {
        Some(counts) => fitting_count(count, counts),
        None => count,
    };

    let old = COUNT.swap(count, Ordering::Relaxed);
    // Nothing is built before the pipelines are.
    if old == count || !Pipelines::ready() {
        return;
    }

    log::info!("sample count goes from {old} to {count}");

    Pipelines::rebuild();
    ui_drawer::drop_pipelines();
    #[cfg(feature = "level")]
    {
        crate::level_drawer::drop_pipelines();
        crate::game_drawer::drop_pipelines();
    }
    #[cfg(feature = "scene")]
    crate::scene_drawer::drop_pipelines();
    TextBrushes::rebuild();
    AppHandler::window().state.sample_count_changed();

    damage::whole_next("the sample count changed");
    request_frame();
}

/// A browser on WebGL gets no multisampling. That is the path of old and
/// weak devices, the Mali-G51 of an LG C1 TV drew one label at 10 frames a
/// second with 4 samples at 1080p and at 48 with 1.
///
/// An iPhone draws 1 sample. Its screen is 3x, so the rough edges of 1
/// sample are hard to see, and 1 sample is half the GPU work. It is also
/// the only count that keeps a partial frame there, see `docs/damage.md`.
fn default_sample_count(backend: Option<Backend>, browser: bool, iphone: bool) -> u32 {
    if iphone || (browser && backend == Some(Backend::Gl)) {
        1
    } else {
        4
    }
}

#[cfg(test)]
mod test {
    use wgpu::{Backend, TextureFormatFeatureFlags as Flags};

    use super::{asked_count, default_sample_count, drawable_counts, fitting_count};

    // A count the device cannot draw ends the app in wgpu.
    #[test]
    fn a_count_the_device_cannot_draw_goes_down() {
        assert_eq!(fitting_count(2, &[1, 4]), 1);
        assert_eq!(fitting_count(2, &[1, 2, 4]), 2);
        assert_eq!(fitting_count(4, &[1, 2, 4]), 4);
        assert_eq!(fitting_count(4, &[1, 2]), 2);
        assert_eq!(fitting_count(1, &[1, 4]), 1);
    }

    #[test]
    fn several_samples_need_both_formats_and_a_resolve() {
        let all = Flags::MULTISAMPLE_X2 | Flags::MULTISAMPLE_X4 | Flags::MULTISAMPLE_RESOLVE;
        let spec = Flags::MULTISAMPLE_X4 | Flags::MULTISAMPLE_RESOLVE;
        assert_eq!(drawable_counts(all, all), [1, 2, 4]);
        assert_eq!(drawable_counts(all, Flags::MULTISAMPLE_X4), [1, 4]);
        assert_eq!(drawable_counts(spec, all), [1, 4]);
        assert_eq!(
            drawable_counts(Flags::MULTISAMPLE_X2 | Flags::MULTISAMPLE_X4, all),
            [1]
        );
        assert_eq!(drawable_counts(Flags::empty(), Flags::empty()), [1]);
    }

    // A link with `?hilen_msaa=9` stopped the page of whoever opened it.
    #[test]
    fn a_bad_count_keeps_the_default() {
        assert_eq!(asked_count(None, 4), 4);
        assert_eq!(asked_count(Some("1"), 4), 1);
        assert_eq!(asked_count(Some("2"), 4), 2);
        assert_eq!(asked_count(Some("9"), 4), 4);
        assert_eq!(asked_count(Some("x"), 1), 1);
        assert_eq!(asked_count(Some(""), 4), 4);
    }

    #[test]
    fn a_browser_on_webgl_draws_one_sample() {
        assert_eq!(default_sample_count(Some(Backend::Gl), true, false), 1);
    }

    #[test]
    fn a_browser_on_webgpu_keeps_four_samples() {
        assert_eq!(default_sample_count(Some(Backend::BrowserWebGpu), true, false), 4);
    }

    #[test]
    fn native_keeps_four_samples_on_every_backend() {
        assert_eq!(default_sample_count(Some(Backend::Gl), false, false), 4);
        assert_eq!(default_sample_count(Some(Backend::Metal), false, false), 4);
        assert_eq!(default_sample_count(None, false, false), 4);
    }

    #[test]
    fn an_iphone_draws_one_sample() {
        assert_eq!(default_sample_count(Some(Backend::Metal), false, true), 1);
    }
}
