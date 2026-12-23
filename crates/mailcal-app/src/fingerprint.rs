//! A short name for something whose own words are not to be stored, such as in the preferences
//! file, which is plain text.

/// An FNV-1a hash over parts: the same parts have the same fingerprint on every launch and in
/// every build.
pub(crate) struct Fingerprint(u64);

impl Fingerprint {
    pub(crate) const fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    /// Adds the next part. A part absent and a part empty are told apart, and no part runs into
    /// the next.
    pub(crate) fn feed(&mut self, part: Option<&str>) {
        let bytes = part.map_or(&[0xff][..], str::as_bytes);
        for byte in bytes.iter().chain(&[0x00]) {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    pub(crate) fn finish(self) -> String {
        format!("{:016x}", self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::Fingerprint;

    fn of(parts: &[Option<&str>]) -> String {
        let mut print = Fingerprint::new();
        for part in parts {
            print.feed(*part);
        }
        print.finish()
    }

    /// Files hold these, so a build that names the same parts otherwise forgets what they say.
    #[test]
    fn a_fingerprint_is_the_same_in_every_build() {
        assert_eq!(of(&[]), "cbf29ce484222325");
        assert_eq!(of(&[Some("")]), "af63bd4c8601b7df");
    }

    #[test]
    fn parts_are_told_apart() {
        assert_ne!(of(&[None]), of(&[Some("")]));
        assert_ne!(of(&[Some("ab"), Some("c")]), of(&[Some("a"), Some("bc")]));
    }
}
