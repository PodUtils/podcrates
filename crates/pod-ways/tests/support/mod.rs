use pod_ways::Facts;

pub fn facts(id: &str, cost: u32, rescue_only: bool) -> Facts {
    Facts {
        id: id.into(),
        kind: "test".into(),
        provider: id.into(),
        cost,
        rescue_only,
        sealed_only: false,
        data_limit: None,
        session_bytes: None,
        greeting_limit: None,
        public: false,
    }
}
