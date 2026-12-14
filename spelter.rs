use sharing_is_caring::Settings;
use spelter_cloudflare::{BrowserWasm, Website, WorkerBuild};

fn main() -> Website {
    let worker = WorkerBuild::rust()
        .profile("worker")
        .assets("assets")
        .browser(BrowserWasm::new("sharing-links", "pkg/links").feature("browser"));

    Website::new("sharing-is-caring", "sharing.sh")
        .state_d1("spelter-sharing-is-caring")
        .build(worker)
        .bindings(Settings {
            fxtwitter_counts: false,
        })
        .cpu_ms(20)
        .subrequests(8)
}
