# Motionly

A modern, high-performance **Screen Recorder + Built-in Timeline Video Editor** built in **Rust** with GPU-accelerated capture, rendering, smart mouse tracking, and cinematic auto-zoom.

## Features

- **60 FPS Screen, Window & Game Recording**: Windows Graphics Capture (`WGC`) + Direct3D 11 + Hardware-Accelerated Media Foundation encoding (NVENC / AMF / QuickSync) at 1080p, 1440p, and 4K.
- **Separate Audio Tracks**: Independent WASAPI System Loopback & Microphone capture with live VU meters.
- **Smart Mouse Tracking & Cinematic Auto-Zoom**: 120Hz cursor & click tracking with automatic smooth zoom-in, cursor following, and editable timeline keyframes.
- **Built-in GPU Timeline Video Editor**:
  - Cut, trim, split, merge, speed (`0.25x–4x`), and crop tools
  - Multi-track video & audio timeline with real waveforms and fade-in/out
  - Green screen / Chroma key, Gaussian blur, brightness/contrast/saturation, vignette, motion blur, and clip transitions
  - Animated text overlays, custom themes, fonts, and `.srt` subtitle import
  - Undo/Redo & keyboard shortcuts
- **GPU Compositor & Exporter**: Real-time `wgpu` WGSL shader pipeline for both live preview and MP4 hardware-accelerated export.
