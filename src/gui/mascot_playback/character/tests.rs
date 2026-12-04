use super::*;

#[test]
fn a_singer_without_a_psd_shows_the_fallback() {
    let names = [
        "ずんだもん立ち絵素材2.3.psd".to_owned(),
        "四国めたん.psd".to_owned(),
    ];
    assert_eq!(look(&names, "四国めたん"), "四国めたん");
    assert_eq!(look(&names, "春日部つむぎ"), FALLBACK);
    assert_eq!(look(&[], "四国めたん"), FALLBACK);
}
