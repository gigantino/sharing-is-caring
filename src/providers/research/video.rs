use super::{Media, Preview, html};

pub(super) fn attach(preview: &mut Preview, page: &str) {
    let Some(player) = html::explainer(page) else {
        return;
    };
    let Some(key) = player
        .strip_prefix("https://explainers.assets.alphaxiv.org/")
        .and_then(|path| path.strip_suffix(".mp4"))
        .filter(|key| key.len() == 64 && key.bytes().all(|c| c.is_ascii_hexdigit()))
    else {
        return;
    };
    let image = format!("https://explainers.assets.alphaxiv.org/{key}.jpg");
    let media = preview.media.first_mut();
    if let Some(media) = media {
        media.video = Some(player);
    } else {
        preview.media.push(Media {
            image,
            video: Some(player),
            alt: preview.title.clone(),
            ..Media::default()
        });
    }
}
