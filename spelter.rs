use sharing_is_caring::edge;
use spelter_cloudflare::Website;

fn main() -> Website {
    edge::site("sharing-is-caring", "sharing.sh").state_d1("spelter-sharing-is-caring")
}
