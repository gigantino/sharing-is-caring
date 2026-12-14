use sharing_is_caring::Sharing;
use spelter_cloudflare::Website;

fn main() -> Website {
    Sharing::default()
        .site("sharing-is-caring", "sharing.sh")
        .state_d1("spelter-sharing-is-caring")
}
