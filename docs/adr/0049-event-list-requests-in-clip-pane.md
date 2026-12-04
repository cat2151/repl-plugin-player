# ADR 0049: Event List から app への依頼は ClipPane の Cell に積む

- 状態: 採用
- 決定者: user（Event List の pane に試聴・再生・A-B repeat・編集・Undo を足すこと。設計とキーは AI が決め、user が最後にまとめて見直すこと）。依頼の口の形は AI の設計
- 関連: [0007](0007-gui-extensions-as-dll.md)、[0046](0046-project-signal-flow-pane.md)、[0048](0048-event-list-rows-in-clip-pane.md)

## 決定

DLL は `ClipPane.requests`（`Cell<Vec<Request>>`）に依頼を積み、app は pane を描いた直後に取り出して処理する。依頼は `Audition`・`Play`・`Stop`・`Repeat`・`ClearRepeat`・`Edit`・`Undo` の値で、位置は timeline の beat と行の番号だけを持つ。app は依頼ごとに JS（`src/event-list-*.js`）を `Control::eval` で走らせる。

## 理由

DLL が描いた後に app が `Cell` を読む形は、`ClipPane.selected` と Signal Flow の `clicked_*` に既にある。同じ形にすれば、DLL は UAPMD も JS も知らずに済み、app は依頼を描画の外で1か所で処理できる。1 frame に複数のキーが来ても落とさないよう、`Option` でなく `Vec` にした。

beat から秒・clip 内の tick への換算は、ADR 0048 と同じく app が持つ。DLL は行と beat だけを送るので、clip の tick resolution や tempo を知らない。

## 却下した案

- `Frame` に app の関数（callback）を渡す。DLL の境界に関数ポインタと寿命の取り決めが増え、描画中に app の状態を変えることになる。
- DLL が JS の文字列を組み立てて返す。UAPMD の API が DLL に漏れ、検査できない文字列が境界を越える。
