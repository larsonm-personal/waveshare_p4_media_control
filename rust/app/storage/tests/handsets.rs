use json_values::{Json as Value, JsonExt, json};

#[test]
fn bank_review_checks_the_actual_packed_profile_and_drawing() {
    use puck_storage::{handsets, records::*};
    let stock = &handsets::FACTORY[0];
    let (map, svg) = stock.unpack().unwrap();
    let doc = handsets::check(&map, &svg).unwrap();
    let role = doc["device"].as_str().unwrap();
    let index = ROLES.iter().position(|&key| key == role).unwrap();
    let choices = json!({ (role): {"profile":stock.id,"revision":doc["revision"]} });
    let bytes = handsets::factory_pack(&choices).unwrap();
    review(&bytes, &choices).unwrap();
    assert!(review(&bytes, &json!({})).is_err());
    assert!(review(&pack(&Records::default()).unwrap(), &choices).is_err());
    for field in ["profile", "revision"] {
        let mut wrong = choices.clone();
        wrong[role][field] = json!("other");
        assert!(review(&bytes, &wrong).is_err(), "{field}");
    }

    let slots = puck_policy::documents::assets::slots(&bytes).unwrap();
    let pair = Pair::decode(slots[index]).unwrap();
    let profile: Value = json_values::Json::parse(pair.layout()).unwrap();
    let mut records = Records::default();
    let mut drawing = pair.svg().to_vec();
    drawing[0] ^= 1;
    records[index] = compress(pair.layout(), &drawing).unwrap();
    assert!(review(&pack(&records).unwrap(), &choices).is_err());

    for (field, value) in [
        ("device", json!("unknown")),
        ("id", json!("other")),
        ("revision", json!(0)),
        ("revision", json!(3 + profile["revision"].as_u64().unwrap())),
        ("buttons", json!([])),
    ] {
        let mut bad = profile.clone();
        bad[field] = value;
        records[index] = compress(bad.to_string().as_bytes(), pair.svg()).unwrap();
        assert!(
            review(&pack(&records).unwrap(), &choices).is_err(),
            "{field}"
        );
    }
    for (field, value) in [
        ("width", json!(0)),
        ("height", json!(8193)),
        ("sha256", json!("c".repeat(64))),
    ] {
        let mut bad = profile.clone();
        bad["image"][field] = value;
        records[index] = compress(bad.to_string().as_bytes(), pair.svg()).unwrap();
        assert!(
            review(&pack(&records).unwrap(), &choices).is_err(),
            "{field}"
        );
    }
}
