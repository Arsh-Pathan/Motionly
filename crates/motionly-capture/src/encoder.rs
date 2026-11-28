use crate::d3d11::D3D11Context;
use anyhow::Context;
use motionly_core::EncoderPreference;
use std::path::Path;
use windows::Win32::Graphics::Direct3D11::ID3D11Texture2D;
use windows::Win32::Media::MediaFoundation::{
    IMF2DBuffer, IMFDXGIDeviceManager, IMFSample, IMFSinkWriter, MF_LOW_LATENCY,
    MF_MT_AVG_BITRATE, MF_MT_DEFAULT_STRIDE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
    MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_MPEG2_PROFILE, MF_MT_PIXEL_ASPECT_RATIO,
    MF_MT_SUBTYPE, MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SINK_WRITER_D3D_MANAGER,
    MF_SINK_WRITER_DISABLE_THROTTLING, MF_VERSION, MFCreateAttributes,
    MFCreateDXGIDeviceManager, MFCreateDXGISurfaceBuffer, MFCreateMediaType,
    MFCreateMemoryBuffer, MFCreateSample, MFCreateSinkWriterFromURL, MFMediaType_Video,
    MFSTARTUP_FULL, MFShutdown, MFStartup, MFVideoFormat_H264, MFVideoFormat_RGB32,
    MFVideoInterlace_Progressive,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Interface};

fn pack_u64(hi: u32, lo: u32) -> u64 {
    ((hi as u64) << 32) | (lo as u64)
}

struct MfSessionGuard;

impl MfSessionGuard {
    fn start() -> anyhow::Result<Self> {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_FULL).context("MFStartup failed")?;
        }
        Ok(Self)
    }
}

impl Drop for MfSessionGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

pub struct MfVideoEncoder {
    sink_writer: IMFSinkWriter,
    stream_index: u32,
    input_width: u32,
    input_height: u32,
    _dxgi_manager: Option<IMFDXGIDeviceManager>,
    pub using_hardware: bool,
    // Must be LAST so MFShutdown runs AFTER sink_writer & dxgi_manager are released
    _mf_guard: MfSessionGuard,
}

impl MfVideoEncoder {
    pub fn new(
        output_path: &Path,
        input_width: u32,
        input_height: u32,
        output_width: u32,
        output_height: u32,
        fps: u32,
        bitrate_mbps: u32,
        preference: EncoderPreference,
        d3d: Option<&D3D11Context>,
    ) -> anyhow::Result<Self> {
        let _guard_init = MfSessionGuard::start()?;

        let in_w = (input_width.max(2)) & !1;
        let in_h = (input_height.max(2)) & !1;
        let out_w = (output_width.max(2)) & !1;
        let out_h = (output_height.max(2)) & !1;

        let try_hw = preference != EncoderPreference::Software;
        if try_hw {
            if let Ok(enc) = Self::create_writer(
                output_path,
                in_w,
                in_h,
                out_w,
                out_h,
                fps,
                bitrate_mbps,
                true,
                d3d,
            ) {
                return Ok(enc);
            }
        }

        Self::create_writer(
            output_path,
            in_w,
            in_h,
            out_w,
            out_h,
            fps,
            bitrate_mbps,
            false,
            None,
        )
    }

    fn create_writer(
        output_path: &Path,
        in_w: u32,
        in_h: u32,
        out_w: u32,
        out_h: u32,
        fps: u32,
        bitrate_mbps: u32,
        hardware: bool,
        d3d: Option<&D3D11Context>,
    ) -> anyhow::Result<Self> {
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 4)?;
            let attrs = attrs.context("MFCreateAttributes returned None")?;

            attrs.SetUINT32(
                &MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS,
                if hardware { 1 } else { 0 },
            )?;
            attrs.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
            attrs.SetUINT32(&MF_LOW_LATENCY, 1)?;

            let mut dxgi_manager_keep = None;
            if hardware {
                if let Some(d3d_ctx) = d3d {
                    let mut reset_token: u32 = 0;
                    let mut mgr: Option<IMFDXGIDeviceManager> = None;
                    if MFCreateDXGIDeviceManager(&mut reset_token, &mut mgr).is_ok() {
                        if let Some(mgr) = mgr {
                            if mgr.ResetDevice(&d3d_ctx.device, reset_token).is_ok() {
                                let _ = attrs.SetUnknown(&MF_SINK_WRITER_D3D_MANAGER, &mgr);
                                dxgi_manager_keep = Some(mgr);
                            }
                        }
                    }
                }
            }

            let url = HSTRING::from(output_path.as_os_str());
            let sink_writer = MFCreateSinkWriterFromURL(&url, None, Some(&attrs))
                .context("MFCreateSinkWriterFromURL failed")?;

            // Output H.264 Media Type
            let out_type = MFCreateMediaType()?;
            out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
            out_type.SetUINT32(&MF_MT_AVG_BITRATE, bitrate_mbps.max(2) * 1_000_000)?;
            out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            out_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(out_w, out_h))?;
            out_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps.max(1), 1))?;
            out_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
            // eAVEncH264VProfile_High = 100
            let _ = out_type.SetUINT32(&MF_MT_MPEG2_PROFILE, 100);

            let stream_index = sink_writer.AddStream(&out_type)?;

            // Input RGB32 (BGRA8 top-down) Media Type
            let in_type = MFCreateMediaType()?;
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            in_type.SetUINT64(&MF_MT_FRAME_SIZE, pack_u64(in_w, in_h))?;
            in_type.SetUINT64(&MF_MT_FRAME_RATE, pack_u64(fps.max(1), 1))?;
            in_type.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pack_u64(1, 1))?;
            let _ = in_type.SetUINT32(&MF_MT_DEFAULT_STRIDE, (in_w * 4) as u32);

            sink_writer.SetInputMediaType(stream_index, &in_type, None)?;
            sink_writer.BeginWriting()?;

            let mf_guard = MfSessionGuard::start()?;
            Ok(Self {
                sink_writer,
                stream_index,
                input_width: in_w,
                input_height: in_h,
                _dxgi_manager: dxgi_manager_keep,
                using_hardware: hardware,
                _mf_guard: mf_guard,
            })
        }
    }

    /// Zero-copy GPU texture submission when D3D11 DXGI manager is active.
    pub fn write_d3d11_texture(
        &self,
        texture: &ID3D11Texture2D,
        timestamp_100ns: i64,
        duration_100ns: i64,
    ) -> anyhow::Result<()> {
        unsafe {
            let buffer = MFCreateDXGISurfaceBuffer(
                &ID3D11Texture2D::IID,
                texture,
                0,
                false,
            )?;
            if let Ok(buf2d) = buffer.cast::<IMF2DBuffer>() {
                let len = buf2d.GetContiguousLength()?;
                buffer.SetCurrentLength(len)?;
            } else {
                buffer.SetCurrentLength(self.input_width * self.input_height * 4)?;
            }

            let sample: IMFSample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(timestamp_100ns)?;
            sample.SetSampleDuration(duration_100ns)?;
            self.sink_writer.WriteSample(self.stream_index, &sample)?;
        }
        Ok(())
    }

    pub fn write_bgra_bytes(
        &self,
        bgra: &[u8],
        src_width: u32,
        src_height: u32,
        timestamp_100ns: i64,
        duration_100ns: i64,
    ) -> anyhow::Result<()> {
        let copy_w = src_width.min(self.input_width) as usize;
        let copy_h = src_height.min(self.input_height) as usize;
        let dst_stride = (self.input_width * 4) as usize;
        let src_stride = (src_width * 4) as usize;
        let total_bytes = dst_stride * self.input_height as usize;

        unsafe {
            let buffer = MFCreateMemoryBuffer(total_bytes as u32)?;
            let mut dst_ptr: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut dst_ptr, None, None)?;

            std::ptr::write_bytes(dst_ptr, 0, total_bytes);
            for y in 0..copy_h {
                let s_off = y * src_stride;
                let d_off = y * dst_stride;
                let row_bytes = copy_w * 4;
                if s_off + row_bytes <= bgra.len() {
                    std::ptr::copy_nonoverlapping(
                        bgra.as_ptr().add(s_off),
                        dst_ptr.add(d_off),
                        row_bytes,
                    );
                }
            }

            buffer.Unlock()?;
            buffer.SetCurrentLength(total_bytes as u32)?;

            let sample: IMFSample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(timestamp_100ns)?;
            sample.SetSampleDuration(duration_100ns)?;
            self.sink_writer.WriteSample(self.stream_index, &sample)?;
        }
        Ok(())
    }

    pub fn finalize(self) -> anyhow::Result<()> {
        unsafe {
            self.sink_writer.Finalize()?;
        }
        Ok(())
    }
}
