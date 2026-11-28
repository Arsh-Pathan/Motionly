pub mod evaluator;
pub mod history;
pub mod project;
pub mod timeline;
pub mod zoom;

pub use evaluator::{EvaluatedFrame, EvaluatedTextOverlay, EvaluatedVideoLayer, evaluate_timeline};
pub use history::CommandHistory;
pub use project::{
    AccentTheme, CaptureSourceInfo, CaptureSourceKind, EncoderPreference, ExportSettings, FpsPreset,
    HotkeyConfig, KeyCombo, MotionlyProject, RecordingSettings, ResolutionPreset, vk_name,
};
pub use timeline::{
    AudioClip, AudioTrack, ChromaKeyConfig, ClipEffects, CropRect, TextAnimation, TextOverlay,
    TextTheme, Timeline, Transform2D, TransitionKind, TransitionSpec, VideoClip, VideoTrack,
};
pub use zoom::{
    AutoZoomConfig, CameraState, EasingType, MouseButton, MouseClickEvent, MouseSample, MouseTrack,
    ZoomKeyframe, evaluate_camera, generate_auto_zoom_keyframes,
};
