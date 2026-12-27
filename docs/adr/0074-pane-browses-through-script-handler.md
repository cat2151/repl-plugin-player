# ADR 0074: buffer の pane から選ぶときは、pane は何を選ぶかだけを script の handler へ返し、script が player の browser を開く

- 状態: 採用
- 決定者: user（Breakbeat pane で drum kit と effect を選べること・選ぶと全段と timeline の上書きまで自動で作り直すこと・選ぶ手段は pane の combo でなく cat-plugin-player の drum kit browser と effect browser をこのアプリの基本どおりに呼び出すこと・入口は段の右クリックと pane の上のボタンにすること・browser は今使っている物を選んだ状態で開くこと・effect は通る順に1つずつボタンで並べ、段ごとに替える・足す・外すができること）。pane と script の間で運ぶ形は AI の設計
- 関連: [0068](0068-dll-data-model-boundary-json-on-second-layer.md)（中身を解釈するのはその層だけ）、[0072](0072-virtual-timeline-render-in-cancelled-step.md)（作り直しの render）、[0073](0073-buffer-preview-added-at-master-hook.md)（pane のクリックを `Cell` で返す形）

## 決定

1. pane は段の右クリックかボタンで「何を選ぶか」の key（Breakbeat pane では `drum.mid` の段と `drum kit` ボタンが `kit`、`drum.wav` の段が最後の effect の `effect`、effect のボタンが `effect:<番号>`、その右クリックが外す `effect-off:<番号>`、`+` ボタンが effect の数を番号にした `effect:<番号>`、`drum pattern` ボタンが `pattern`、まだ作られていない `drum-dry.wav` の段のクリックが `dry`）を `BuffersPane.browse`（試聴の `preview` と同じ `Cell`）へ返し、app はそれを `repl.buffers.browse(key)` として eval する。
2. `repl.buffers.browse` は script が `repl.buffers.onBrowse(handler)` で登録した handler（1つだけ、登録し直すと置き換わる）を呼ぶ。browser を開く・選ばれた物で作り直すのは handler（snippet）が持つ。
3. snippet は `repl.patchBrowser`（`cell:false`）で player の browser を開き、選択は task で受ける（`builtin/lib/browser.js` の `start`）。開くときに今使っている物を `current` で渡し、app はそれを player の `NodeBrowser` で送る。選択の state は、選ぶたびに同じ file へ上書きされるので、選んだ時点で kit と段ごとの buffer（`kit.state`・`effect-<n>.state`）へ写し、作り直しはそこから読む。
4. `pattern` だけは browser を開かず、handler が phrase を専用の track に置いて Step Sequencer で開く。pane から見れば「script に何を頼むか」の key が1つ増えただけで、経路は同じ。
5. `dry` も browser を開かず、handler が drum の phrase を effect なしで render して `drum-dry.wav` に置き、そのまま試聴を鳴らす。作るのは click されたときだけで、phrase か kit が変わるまで残す。作り直しと音符の編集は、走っている dry の render を取り消す（`builtin/lib/breakbeat.js` の `aside`）。
6. effect のボタンの名前は、script が列を変えるたびに buffer `effects.json`（文字列の配列）へ置き、pane がほかの buffer と同じに読む。pane は名前の意味を知らず、番号だけを返す。

## 理由

- pane が catalog の entry の形も player との IPC も知らずに済む。選んだ物の使い方（kit は instrument、effect は列のその番号の1つ）は snippet にあり、user が snippet を直すだけで変えられる。
- pane から script を動かす口は、試聴で既に「`Cell` で返し、app が JS の入口を eval する」形がある。同じ形にした。
- browser の選択を cell の中の loop（`browser.js` の `run`）で待つと、browser を開いている間 frame が止まり、作り直しの render（task で進む）も進まない。task で受ければ、選ぶたびに pane が作り直しを描く。
- `NodeBrowser` は要求ごとに番号を持ち、player は選択と「閉じた」にそれを付けて返す。browser を開いたままボタンを押し直しても、前の browser の分と取り違えない。
- 5: render は再生中の loop を止める（ADR 0072）。試聴の click は元から loop を止めるので、そこで作れば余計な途切れが出ない。

## 却下した案

- **effect の名前の一覧を渡す専用の API と `BuffersPane` の field を足す。** buffer なら、script から pane へ渡る経路が既にある。
- **`drum-dry.wav` を、result の loop が鳴り始めた後に自動で作る。** 作り直しのたびに、鳴り始めた loop が約 1.8 秒止まる。
- **`drum-dry.wav` を result より先に作る。** 比べるときにしか使わない render の分だけ、loop の始まりが毎回遅れる。
- **pane の上に kit と effect の combo を置き、script が置く選択肢の buffer から選ぶ。** 実装して使った結果、user が NG とした（browser をこのアプリの基本どおりに呼び出すことを求めた）。
- **app が pane の右クリックで `repl.patchBrowser.open` を直接 eval する。** 選択を受け取る側（作り直し）が script にあるので、開いたことを script に別の口で知らせることになる。開くのも受けるのも handler にまとめた。
- **選択の state を kind ごとの file に分けて書く（`patch_browse.rs` を変える）。** 1つの snippet の都合で browser の共通の口を変えることになる。snippet が buffer へ写せば足りる。

## 結果

- 選んだ物は handler の closure と state の buffer にだけあり、snippet を選び直すと snippet の既定（`params.kit`・`params.effects`）に戻る。project には保存しない。
- 今の kit を渡して開いた drum kit browser は、kit を選ぶたびにこのアプリへ送る（player だけで試聴してから決める動きにはならない）。`NodeBrowser` で開いた player の動きで、Signal Graph から開くときと同じ。
- handler は1つなので、buffer の pane から選ぶ snippet を2つ同時には使えない（後から走った方が勝つ）。
