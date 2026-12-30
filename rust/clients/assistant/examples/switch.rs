//! Decode two recorded switch states without contacting a server.
fn main() {
    for state in ["off", "on"] {
        let body = format!(r#"{{"entity_id":"switch.example","state":"{state}"}}"#);
        let before = assistant_client::decode("switch.example", 200, body).unwrap();
        assert_eq!(before.state, state);
    }
}

#[test]
fn reports_both_states() {
    main();
}
