# ADR 0082: 演奏パッドのフレーズは16分に寄せ、`repl.sequence` で繰り返す

- 状態: 採用
- 決定者: user（左手のキーで弾いたフレーズを repeat し、右 pad で音色を替えること。最初のキーから1小節を BPM128 の16分に寄せて自動で repeat し、`Space` で止めて捨てること）。`repl.sequence` を使うことは AI の設計
- 関連: [ADR 0042](0042-arpeggiator-as-timeline-clip.md)（こちらは timeline の clip を選んだ）

## 決定と理由

- **フレーズは timeline に置かず、`repl.sequence` の step にする。** 発音の時刻は Rust の sample clock が決め、JS は時計を持たない。transport が止まっていても鳴り、project の内容を変えない。
- **音色の切り替えは、同じ sequence の `track` の差し替えにする。** 位相を変えずに次の step から新しい音色で続く。
- **録音も sequence の step で測る。** 最初のキーで休みだけの sequence を始め、各キーを近い16分に寄せて、鳴り終えた音から step に足す。録音と repeat の時計が1つなので、2小節目の頭がずれない。

## 却下した案

- **timeline の clip にして loop させる。** 再生の開始と停止にフレーズが巻き込まれ、演奏のたびに project の内容が変わる。右 pad で音色を替えるには clip を別の track へ移すことになる。
- **JS の task が時刻を見て Note On を送る。** UI の止まりがそのまま発音の遅れになる。

## 結果と制限

弾いたままの揺れは残らない。`repl.sequence` は同時に1つなので、フレーズの間は JC-303 の連打をせず、script の sequence も止まる。step の数の上限で、フレーズは2小節までになる。
