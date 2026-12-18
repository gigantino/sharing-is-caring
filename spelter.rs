use sharing_is_caring::Sharing;
use spelter_cloudflare::Website;

fn main() -> Website {
    let mut sharing = Sharing::default();
    sharing.x.fxtwitter_previews = true;
    sharing
        .site("sharing-is-caring", "sharing.sh")
        .state_d1("spelter-sharing-is-caring")
}
