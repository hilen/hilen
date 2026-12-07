use std::sync::Arc;

use anyhow::Result;
use log::{info, warn};
use wgpu::{Adapter, CompositeAlphaMode, Device, Instance, SurfaceConfiguration};
use winit::window::Window;

use crate::{gm::flat::Size, window::window::surface_config_with_size};

pub(crate) struct Surface {
    pub presentable: wgpu::Surface<'static>,
    /// How the system mixes a see-through window with what is behind it,
    /// `None` for a solid window. Every configure keeps it, a resize too.
    see_through:     Option<CompositeAlphaMode>,
}

impl Surface {
    pub fn new(
        instance: &Instance,
        adapter: &Adapter,
        device: &Device,
        size: Size<u32>,
        window: Arc<Window>,
        see_through: bool,
    ) -> Result<Self> {
        if size.width == 0 || size.height == 0 {
            panic!("Invalid surface size: {size:?}")
        }

        let presentable = instance.create_surface(window.clone())?;

        let surface_caps = presentable.get_capabilities(adapter);

        info!("surface_caps: {surface_caps:?}");
        info!("limits: {:?}", adapter.limits());

        let see_through = if see_through {
            let mode = see_through_mode(&surface_caps.alpha_modes);
            if mode.is_none() {
                warn!(
                    "The surface offers no see-through mode, only {:?}, the window stays solid",
                    surface_caps.alpha_modes
                );
            }
            mode
        } else {
            None
        };

        let surface = Self {
            presentable,
            see_through,
        };
        surface.configure(device, size);
        Ok(surface)
    }

    pub fn configure(&self, device: &Device, size: impl Into<Size<u32>>) {
        self.presentable.configure(device, &self.config(size.into()));
    }

    fn config(&self, size: Size<u32>) -> SurfaceConfiguration {
        let mut config = surface_config_with_size(size);
        if let Some(mode) = self.see_through {
            config.alpha_mode = mode;
        }
        config
    }

    /// The desktop shows through where the frame has no alpha. A page has
    /// 1 window, never see-through.
    #[cfg(not_wasm)]
    pub fn see_through(&self) -> bool {
        self.see_through.is_some()
    }
}

/// The frame is drawn with its colors already multiplied by their alpha, so
/// that mode comes first. Metal lists only the other one, and Core Animation
/// reads the layer as premultiplied anyway.
pub(crate) fn see_through_mode(modes: &[CompositeAlphaMode]) -> Option<CompositeAlphaMode> {
    [
        CompositeAlphaMode::PreMultiplied,
        CompositeAlphaMode::PostMultiplied,
    ]
    .into_iter()
    .find(|mode| modes.contains(mode))
}

#[cfg(test)]
mod test {
    use wgpu::CompositeAlphaMode::{Auto, Inherit, Opaque, PostMultiplied, PreMultiplied};

    use super::see_through_mode;

    #[test]
    fn premultiplied_comes_first_and_an_opaque_surface_has_no_see_through_mode() {
        assert_eq!(
            see_through_mode(&[Opaque, PostMultiplied, PreMultiplied]),
            Some(PreMultiplied)
        );
        assert_eq!(see_through_mode(&[Opaque, PostMultiplied]), Some(PostMultiplied));
        assert_eq!(see_through_mode(&[Opaque, Auto, Inherit]), None);
    }
}
