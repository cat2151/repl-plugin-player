# ADR 0074: buffer の pane から選ぶときは、pane は何を選ぶかだけを script の handler へ返し、script が player の browser を開く

- 状態: 採用
- 決定者: user（Breakbeat pane で drum kit と effect を選べること・選ぶと全段と timeline の上書きまで自動で作り直すこと・選ぶ手段は pane の combo でなく cat-plugin-player の drum kit browser と effect browser をこのアプリの基本どおりに呼び出すこと・入口は段の右クリックと pane の上の `drum kit`・`effect` ボタンにすること）。pane と script の間で運ぶ形は AI の設計
- 関連: [0068](0068-dll-data-model-boundary-json-on-second-layer.md)（中身を解釈するのはその層だけ）、[0072](0072-virtual-timeline-render-in-cancelled-step.md)（作り直しの render）、[0073](0073-buffer-preview-added-at-master-hook.md)（pane のクリックを `Cell` で返す形）

## 決定

1. pane は段の右クリックかボタンで「何を選ぶか」の key（Breakbeat pane では `drum.mid` の段と `drum kit` ボタンが `kit`、`drum.wav` の段と `effect` ボタンが `effect`、`drum pattern` ボタンが `pattern`）を `BuffersPane.browse`（試聴の `preview` と同じ `Cell`）へ返し、app はそれを `repl.buffers.browse(key)` として eval する。
2. `repl.buffers.browse` は script が `repl.buffers.onBrowse(handler)` で登録した handler（1つだけ、登録し直すと置き換わる）を呼ぶ。browser を開く・選ばれた物で作り直すのは handler（snippet）が持つ。
3. snippet は `repl.patchBrowser`（`cell:false`）で player の browser を開き、選択は task で受ける（`builtin/lib/browser.js` の `start`）。選択の state は、選ぶたびに同じ file へ上書きされるので、選んだ時点で key ごとの buffer（`kit.state`・`effect.state`）へ写し、作り直しはそこから読む。
4. `pattern` だけは browser を開かず、handler が phrase を専用の track に置いて Step Sequencer で開く。pane から見れば「script に何を頼むか」の key が1つ増えただけで、経路は同じ。

## 理由

- pane が catalog の entry の形も player との IPC も知らずに済む。選んだ物の使い方（kit は instrument、effect は effect の段）は snippet にあり、user が snippet を直すだけで変えられる。
- pane から script を動かす口は、試聴で既に「`Cell` で返し、app が JS の入口を eval する」形がある。同じ形にした。
- browser の選択を cell の中の loop（`browser.js` の `run`）で待つと、browser を開いている間 frame が止まり、作り直しの render（task で進む）も進まない。task で受ければ、選ぶたびに pane が作り直しを描く。

## 却下した案

- **pane の上に kit と effect の combo を置き、script が置く選択肢の buffer から選ぶ。** 実装して使った結果、user が NG とした（browser をこのアプリの基本どおりに呼び出すことを求めた）。
- **app が pane の右クリックで `repl.patchBrowser.open` を直接 eval する。** 選択を受け取る側（作り直し）が script にあるので、開いたことを script に別の口で知らせることになる。開くのも受けるのも handler にまとめた。
- **選択の state を kind ごとの file に分けて書く（`patch_browse.rs` を変える）。** 1つの snippet の都合で browser の共通の口を変えることになる。snippet が buffer へ写せば足りる。

## 結果

- 選んだ物は handler の closure と state の buffer にだけあり、snippet を選び直すと snippet の既定（`params.kit`・`params.effect`）に戻る。project には保存しない。
- handler は1つなので、buffer の pane から選ぶ snippet を2つ同時には使えない（後から走った方が勝つ）。
