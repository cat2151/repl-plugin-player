use super::*;

fn voice(name: &str, style_id: u32, style_name: &str) -> Voice {
    Voice {
        speaker_uuid: name.into(),
        name: name.into(),
        style_id,
        style_name: style_name.into(),
    }
}

#[test]
fn a_failed_list_is_fetched_again_after_the_retry_interval() {
    let ready = Catalog::Ready(vec![Voice::default()].into());
    let failed = Catalog::Failed("down".into());
    assert!(due(&Catalog::Loading, false, None));
    assert!(!due(&Catalog::Loading, true, None));
    assert!(!due(&ready, false, None));
    assert!(!due(&failed, false, Some(RETRY / 2)));
    assert!(due(&failed, false, Some(RETRY)));
    assert!(!due(&failed, true, Some(RETRY * 2)));
}

#[test]
fn both_names_pick_the_singer_and_a_missing_one_lists_what_can_be_sung() {
    let voices = [
        voice("ずんだもん", 3003, "ノーマル"),
        voice("四国めたん", 3002, "ノーマル"),
        voice("四国めたん", 3000, "あまあま"),
    ];
    let style_id = |character, style| resolve(&voices, character, style).map(|v| v.style_id);
    assert_eq!(style_id(Some("四国めたん"), Some("あまあま")), Ok(3000));
    assert_eq!(style_id(Some("ずんだもん"), Some("ノーマル")), Ok(3003));

    for (character, style) in [(None, None), (None, Some("ノーマル"))] {
        let error = style_id(character, style).unwrap_err();
        assert!(error.contains("ずんだもん, 四国めたん"), "{error}");
    }
    let style = style_id(Some("四国めたん"), None).unwrap_err();
    assert!(style.contains("四国めたん"), "{style}");
    assert!(style.contains("ノーマル, あまあま"), "{style}");

    let character = style_id(Some("東北ずん子"), None).unwrap_err();
    assert!(character.contains("東北ずん子"), "{character}");
    assert!(character.contains("ずんだもん, 四国めたん"), "{character}");
    let style = style_id(Some("四国めたん"), Some("ささやき")).unwrap_err();
    assert!(style.contains("ささやき"), "{style}");
    assert!(style.contains("ノーマル, あまあま"), "{style}");
}
