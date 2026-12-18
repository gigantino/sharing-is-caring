#![cfg(all(feature = "deploy", not(target_arch = "wasm32")))]

use sharing_is_caring::Sharing;

#[tokio::test]
async fn the_application_supplies_its_worker_to_another_stack() {
    let app = Sharing::default()
        .site("another-stack", "example.org")
        .app();
    let doc = app.document(&Default::default()).await.unwrap().write();
    let worker = doc["resources"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["type"] == "Cloudflare.WorkerScript")
        .expect("the app must declare its Worker");
    let props = &worker["props"];

    assert_eq!(doc["stack"], "another-stack");
    assert_eq!(props["name"], doc["outputs"]["worker"]);
    assert_eq!(props["vars"]["FXTWITTER_COUNTS"], "false");
    assert_eq!(props["vars"]["FXTWITTER_PREVIEWS"], "false");
    assert_eq!(props["cpu_ms"], 20);
    assert_eq!(props["subrequests"], 9);
}

#[tokio::test]
async fn the_x_feature_controls_the_setting_for_this_stack() {
    let sharing = Sharing {
        x: sharing_is_caring::providers::X {
            fxtwitter_previews: true,
            ..Default::default()
        },
    };
    let app = sharing.site("other", "example.org").app();
    let doc = app.document(&Default::default()).await.unwrap().write();
    let vars = &doc["resources"][0]["props"]["vars"];
    assert_eq!(
        vars,
        &serde_json::json!({"FXTWITTER_COUNTS": "false", "FXTWITTER_PREVIEWS": "true"})
    );
}
