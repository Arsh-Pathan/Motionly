use crate::d3d11::D3D11Context;
use anyhow::Context;
use motionly_core::CaptureSourceKind;
use windows::Graphics::Capture::{
    Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::WinRT::Direct3D11::IDirect3DDxgiInterfaceAccess;
use windows::Win32::System::WinRT::Graphics::Capture::IGraphicsCaptureItemInterop;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::core::Interface;

pub struct WgcSession {
    pub item: GraphicsCaptureItem,
    pub frame_pool: Direct3D11CaptureFramePool,
    pub session: GraphicsCaptureSession,
    pub width: u32,
    pub height: u32,
}

impl WgcSession {
    pub fn start(
        d3d: &D3D11Context,
        source: &CaptureSourceKind,
        capture_cursor: bool,
    ) -> anyhow::Result<Self> {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }

        let interop = windows::core::factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()
            .context("Failed to get IGraphicsCaptureItemInterop (Windows 10 1903+ required)")?;

        let item: GraphicsCaptureItem = match source {
            CaptureSourceKind::Monitor { hmonitor, .. } => unsafe {
                interop
                    .CreateForMonitor(HMONITOR(*hmonitor as *mut _))
                    .context("CreateForMonitor failed")?
            },
            CaptureSourceKind::Window { hwnd, .. } => unsafe {
                interop
                    .CreateForWindow(HWND(*hwnd as *mut _))
                    .context("CreateForWindow failed (window may have closed)")?
            },
        };

        let size = item.Size()?;
        let width = size.Width.max(2) as u32;
        let height = size.Height.max(2) as u32;

        let frame_pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
            &d3d.winrt_device,
            D3D11Context::pixel_format(),
            2,
            size,
        )
        .context("Direct3D11CaptureFramePool::CreateFreeThreaded failed")?;

        let session = frame_pool
            .CreateCaptureSession(&item)
            .context("CreateCaptureSession failed")?;

        let _ = session.SetIsCursorCaptureEnabled(capture_cursor);
        // Best-effort borderless capture on Windows 11+
        let _ = session.SetIsBorderRequired(false);

        session.StartCapture().context("StartCapture failed")?;

        Ok(Self {
            item,
            frame_pool,
            session,
            width,
            height,
        })
    }

    pub fn try_get_latest_texture(
        &mut self,
        d3d: &D3D11Context,
    ) -> anyhow::Result<Option<(ID3D11Texture2D, u32, u32)>> {
        let mut latest_tex: Option<ID3D11Texture2D> = None;
        let mut new_w = self.width;
        let mut new_h = self.height;

        while let Ok(frame) = self.frame_pool.TryGetNextFrame() {
            if let Ok(content_size) = frame.ContentSize() {
                let cw = content_size.Width.max(2) as u32;
                let ch = content_size.Height.max(2) as u32;
                if cw != self.width || ch != self.height {
                    new_w = cw;
                    new_h = ch;
                }
            }
            if let Ok(surface) = frame.Surface() {
                if let Ok(access) = surface.cast::<IDirect3DDxgiInterfaceAccess>() {
                    if let Ok(tex) = unsafe { access.GetInterface::<ID3D11Texture2D>() } {
                        latest_tex = Some(tex);
                    }
                }
            }
        }

        if new_w != self.width || new_h != self.height {
            self.width = new_w;
            self.height = new_h;
            let _ = self.frame_pool.Recreate(
                &d3d.winrt_device,
                D3D11Context::pixel_format(),
                2,
                windows::Graphics::SizeInt32 {
                    Width: new_w as i32,
                    Height: new_h as i32,
                },
            );
        }

        Ok(latest_tex.map(|t| (t, self.width, self.height)))
    }
}

impl Drop for WgcSession {
    fn drop(&mut self) {
        let _ = self.session.Close();
        let _ = self.frame_pool.Close();
    }
}
