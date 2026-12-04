# ADR 0061: VOICEVOX engine の port を cat-smf-editor の settings.toml から読む

- 状態: 採用
- 決定者: user（port を決め打ちせず、cat-smf-editor の設定を参照する。DRY原則に則り、かつ user が変更可能にすることを優先した）。キーの置き場所と既定値の置き場は AI の設計。
- 関連: [0059](0059-voicevox-phrase-as-audio-clip.md)

## 決定

- 両アプリが繋ぐ VOICEVOX engine の port は、cat-smf-editor の `%LOCALAPPDATA%\cat-smf-editor\settings.toml` の `voicevox_port` で決める。cat-smf-editor は `run.exe` を起動するときの `--port` にも同じ値を使う。
- ファイルかキーが無ければ VOICEVOX 本体と同じ 50021 を使う。この既定値は両アプリが path で参照する `voicevox-voices` の `DEFAULT_PORT` の1か所に置く。
- 読めない・解釈できない `settings.toml` はエラーにし、既定の port へ黙って戻さない。

## 理由

- user の決定により、DRY原則に則り、かつ user が変更可能にすることを優先した。
- `status.json` ではなく `settings.toml` に置く。`settings.toml` は user が書き、アプリが書き戻さないファイルであるため。

## 却下案

- **port を `voicevox-voices` の定数だけで両アプリに揃える。** 1か所にはなるが、user が変更できない。
- **本アプリの `config.toml` に別に持つ。** user は変更できるが、2か所に同じ値を持つことになり、両アプリの port がずれうる。
