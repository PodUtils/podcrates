//! pod-relay-serve: the road of a path, the document of `/health` with the
//! memory of this process, and the unit of systemd of the daemon.

pub fn relay_serve() -> String {
    let road = pod_relay_serve::route::road("/derp");
    let budget = pod_relay_serve::Budget::new(pod_relay_serve::Limits::default());
    let health = pod_relay_serve::health::document(&pod_relay_serve::Roads::default(), &budget);
    let plan = pod_relay_serve::unit::Plan {
        program: "/usr/local/bin/podrelay".into(),
        args: vec!["serve".into()],
        secrets: Vec::new(),
        ceiling: budget.limits().memory,
        write: Vec::new(),
    };
    let unit =
        pod_relay_serve::unit::render(&plan).map_or_else(|e| e.to_string(), |t| format!("{} lines", t.lines().count()));
    format!("pod-relay-serve: /derp is {road:?}; /health ok {}; a unit of {unit}", health["ok"])
}
