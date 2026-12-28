#[cfg(test)]
pub fn recognize(image: RgbaImage) -> Result<String, String> {
    recognize_in(image, Tag::default())
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(from = "String", into = "String")]
pub struct Tag([u8; 32]);
impl From<String> for Tag {
    fn from(value: String) -> Self {
        let mut tag = Tag::default();
        // Migrate old optional recognizers without losing other preferences.
        if value.len() <= 32 && value.is_ascii() && !value.starts_with("pack:") {
            tag.0[..value.len()].copy_from_slice(value.as_bytes())
        }
        tag
    }
}
impl From<Tag> for String {
    fn from(tag: Tag) -> String {
        tag.as_str().into()
    }
}
impl Tag {
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(&self.0)
            .unwrap_or_default()
            .trim_end_matches('\0')
    }
    pub fn label(&self) -> String {
        languages()
            .iter()
            .find(|(id, _)| id == self)
            .map(|(_, name)| name.clone())
            .unwrap_or_else(|| format!("{} (unavailable)", self.as_str()))
    }
}

#[test]
fn old_pack_choices_revert_to_auto() {
    for value in ["pack:ja", "pack:latin"] {
        let saved = serde_json::to_string(value).unwrap();
        let tag: Tag = serde_json::from_str(&saved).unwrap();
        assert_eq!(tag, Tag::default());
        assert_eq!(serde_json::to_string(&tag).unwrap(), r#""""#);
    }
}

pub fn language_id(tag: Tag) -> usize {
    base_languages()
        .iter()
        .position(|v| v.0 == tag)
        .unwrap_or(usize::MAX)
}
pub fn language_by_id(id: usize) -> Option<Tag> {
    base_languages().get(id).map(|v| v.0)
}
pub fn languages() -> Vec<(Tag, String)> {
    base_languages().to_vec()
}
/// Dashboard coordinates are in original pixels: x, y, width, height, text.
pub type TextRegion = (u32, u32, u32, u32, String);
