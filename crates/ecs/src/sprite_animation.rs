use crate::SpriteAnimation;

impl SpriteAnimation {
    /// The clip to start when a scene reloads. A paused or unavailable clip
    /// can retain its runtime selection without becoming an autoplay choice.
    pub fn autoplay_clip(&self) -> Option<&str> {
        let name = self.current_clip.as_deref()?;
        (self.playing && self.has_clip(name)).then_some(name)
    }
}
