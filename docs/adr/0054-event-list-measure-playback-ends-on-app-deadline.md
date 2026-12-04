# ADR 0054: Event List の小節再生は app の期限で止める

- 状態: 採用
- 決定者: user（Event List の見た目と操作を cat-smf-editor に合わせること。`h`/`l` で着いた小節を鳴らすのはその一部）。止める仕組みは AI の設計
- 関連: [0049](0049-event-list-requests-in-clip-pane.md)

## 決定

`Request::Play` に終わりの beat（`end: Option<f64>`）を持たせる。app は `end` があれば、始めた秒から終わりの秒までの長さの `Instant` の期限を控え、期限を過ぎた frame で `src/event-list-play.js` の `stopAt` を呼ぶ。`stopAt` は playhead が終わりの秒の 0.25 秒前から 1 秒後までにあるときだけ止める。次の `Play` か `Stop` で期限を捨てる。

## 理由

UAPMD の sequencer の JS API には「ここまで再生する」が無く、始める・止める・飛ぶ・位置を読むだけである。止める時刻はどこかが持つしかない。試聴の長さを app の `Instant` で持つ仕組みが既にあり、同じ形にすれば DLL は beat だけを送ればよい。

期限の後に playhead を確かめるのは、期限までの間に cell や別の操作が再生を始め直していた場合に、それを止めないためである。

## 却下した案

- JS の timer（`repl.tasks`）で止める。E2E の harness は `Control::poll` を回さないので、止まることを検査できない。
- UAPMD に終わりの位置を持つ再生を足す。依存への補修が要り、薄い wrap の範囲を超える。

## 結果

UI が 1 秒以上止まると期限の後の確認が窓から外れ、小節を過ぎても鳴り続ける。
