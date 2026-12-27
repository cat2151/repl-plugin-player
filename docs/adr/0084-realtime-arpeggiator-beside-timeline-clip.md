# ADR 0084: 途切れないアルペジエーターを、clip を置かない realtime 版として timeline 版と並べる

- 状態: 採用
- 決定者: user（設定を変えるたびに音が途切れるのを無くすことを最重要にしたこと・楽器のアルペジエーターのようにキビキビ反応する体験にすること・timeline 版を残し、やめるかは realtime 版ができた後に検討すること・新しい刻みの最初の線から替えて前の音を伸ばすこと・BPM や音価を変えても今の位置から続けること・曲があれば曲の tempo と拍に合わせて曲の終わりで loop すること・realtime 版の pane に「ループ」の欄を出さないこと・snippet を分けて片方を開くともう片方が止まること・timeline と Note Flow に音符を表示するが clip としては編集も保存もできないことを承認したこと）。`repl.sequence` を広げずに別の時計を Rust で作ること、表示を時計の位置の読み取りから作ることは AI の設計
- 関連: [0042](0042-arpeggiator-as-timeline-clip.md)（timeline 版）、[0037](0037-note-flow-extrapolates-playhead.md)（Note Flow の再生位置）、[0082](0082-pad-phrase-on-repl-sequence.md)（`repl.sequence` に頼る演奏パッド）

## 決定

- `snippets/builtin/lib/arpeggiator.js` の `open`・`play` に、鳴らし方として `'timeline'`（[0042](0042-arpeggiator-as-timeline-clip.md)、既定）か `'realtime'` を渡す。音列の作り方（`notes`）と pane の選択欄は両方で共用し、snippet `try-arpeggiator` と `try-arpeggiator-realtime` で選び分ける。pane の id は同じで、片方を開くともう片方は止まる。
- realtime 版は clip を置かない。JS は `repl.arpeggio.set` で1周分の音列と BPM を渡すだけで、evolve.dll の時計（`evolve-dll/src/arpeggio.rs`）が audio thread で track の入力 event に Note を時刻順に混ぜる。C++ は UAPMD との接続（`uapmd-host/live_arpeggio_api.hpp`）だけを持つ。
- 新しい設定は、受け取った後の新しい刻みの最初の線から鳴らす。それまで鳴っていた音はそこまで伸ばし、plugin へ flush は送らない。音価・キー・BPM を変えても位置は保つ。
- master track に tempo の clip があれば、時計は曲の tempo と再生位置で進み、transport を曲の終わりまで loop する。無ければ pane の BPM で自分の位置を進め、loop は張らない。
- 表示: 時計は最後に鳴らした block の終わりの sample と tick を出し（`repl.arpeggio.place()`）、`src/timeline-read.js` が snapshot に載せる。`timeline-view/src/arpeggio_clip.rs` がその対応から、再生位置の前後（1周と 8 拍）の音符を track の clip として置く。音符は timeline を読み直すたびに、view 全体は作り直さずに置き直す。project の clip にはならない。

## 理由

- user は途切れの無さを最重要とした。[0042](0042-arpeggiator-as-timeline-clip.md) の clip の差し替えは flush を伴い、鳴っていた音が変更の瞬間に切れて次の刻みまで無音になる（8 分・120 BPM で 65〜197 ms）。clip を置いたままでは避けられない。
- `repl.sequence` を広げなかったのは、evolve と演奏パッドが、step が最大 64 で長さが揃うこと・今の step の終わりまで新しい設定を待つこと・`gate` で同じ高さをつなぐこと・再生開始からの sample 数で進むこと・track の入力 event を空にして書くことに頼っているから。アルペジオはそのどれとも逆の動きが要り、1つの時計に入れると設定の分岐だらけになる。
- 曲の無いときは時計が自分で進み、BPM を変えると timeline の拍と時計の tick の対応がその都度変わる。表示を transport や pane の BPM から推定すると BPM の変更後にずれるので、時計自身が言う位置から置く。

## 却下した案

- **`repl.sequence` を広げて鳴らす。** 上の理由。
- **timeline 版を realtime 版に置き換える。** user が、聴き比べてから決めるために残すとした。
- **表示のために clip を置き、中身を差し替える。** 差し替えが flush を伴い、project 保存にも入る。
- **JS で `repl.midi.note` を送る。** 時刻を指定できず、JS が発音時計を持つことになる（`AGENTS.md`「実装言語と責務」）。

## 結果

- realtime 版のアルペジオは project に保存されず、WAV 書き出しにも入らない。要るときは timeline 版を使う。
- timeline pane と Note Flow に出るのは再生位置の前後だけで、曲全体の音符は出ない。曲があるときは loop の範囲の中で折り返して置く。
- 曲の無いときに user が手で張った loop には、時計も表示も付いていかない。
- 再生を止めてもう一度再生すると、最初からでなく止めた位置から続く。
