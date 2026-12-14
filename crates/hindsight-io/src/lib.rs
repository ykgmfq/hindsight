//! Audio sources for the engine: media files through FFmpeg, and the capture interface.

#[cfg(test)]
mod tests {
    // Throwaway check of research R11: it only has to link with the reduced features.
    #[test]
    fn ffmpeg_links_with_the_reduced_features() {
        ffmpeg_next::init().expect("ffmpeg init");
    }
}
