# ADR 0088: `try-amen-break` の kit は sample を全部読んでから鳴らし、track に載せない instance 1つで持ち続ける

- 状態: 採用
- 決定者: user（effect ありの `drum.wav` でも余韻を途切れさせないこと、今の環境の速さを根拠に方式を決めないこと、一度 instance を作った後は読み直さないこと、対象を `try-amen-break` に閉じること）。手段の選択は AI の設計
- 関連: [0072](0072-virtual-timeline-render-in-cancelled-step.md)（render の経路と一時 track）

## 決定

1. `try-amen-break` の kit は、sforzando の state の `streaming` を 0 にして読む（`repl.wholeSamples`）。`drum.wav`・`drum-dry.wav`・Step Sequencer の track のどれも同じにする。`patch.use` / `patch.useSelected` の `wholeFor` で指定し、指定の無い呼び出しは変えない。
2. 同じ state を読んだ instance を、どの track にも載せずに1つだけ残す（`repl.heldInstance`）。render の instance は今までどおり一時 track に作って捨てる。
3. 残した instance は、別の sfz を残すとき、別の snippet を選んで実行するとき、project を読むとき、app を閉じるときに手放す。同じ sfz なら作り直さない。

## 理由

- sforzando は sample の頭だけを先に読み、続きを別 thread で読みながら鳴らす。render は実時間より速く進むので続きが間に合わず、ride や crash の余韻が途切れる。全部読むまで鳴らない state なら、遅い disk では待ちが延びるだけで、音は途切れない。
- sforzando は、同じ process で同じ sfz を読んだ instance の間で sample を共有する。1つ残っていれば、次の instance の kit の読込は約 4.5 秒から約 0.1 秒になる。
- 共有する instance は、先に居た instance の読み方も引き継ぐ。Step Sequencer の track が頭だけ読んだ状態で残っていると、後から `streaming="0"` で読んだ render も途切れる。そのため render だけでなく、この snippet が kit を載せる所を全部同じにする。
- track に載せない instance は、user の track 一覧・undo の履歴・保存する project に現れない。
- UAPMD は project を読むとき、host にある instance を全部 project の物として扱うので、その前に手放す。

## 却下した案

- **render を実時間の8倍などの固定の速さに抑える。** 間に合う速さは disk と sample の量で変わる。遅い環境では途切れ、途切れたことも分からない。
- **`streaming` を大きくする（64〜1024）。** 途切れる所が後ろへずれるだけで、1024 でも差が残る。差が無くなる 2048 では、読込が 0 と同じだけかかる。
- **plugin に offline だと伝える。** sforzando の CLAP に `clap.render` が無く、届かない。
- **同じ譜面を空回ししてから録る。** 2回目・3回目でも差が残る。
- **instance を残さず、render のたびに全部読む。** 編集と dry の click のたびに約5秒待つ。
- **Step Sequencer の track を最初に作り、sample を持つ役にする。** 開いていない track が user の track 一覧に増える。

## 結果

- 最初に loop が始まるまでと、kit を替えたときは、その kit を全部読む時間だけ延びる。1回の呼び出しなので、その間 UI は止まる。
- 残している間、process のメモリは kit の sample の分だけ多い（`01-basic-kit.sfz` で約 1.2GB）。
- Step Sequencer の track は project に保存されるので、開き直すときも kit を全部読む。
- user が同じ kit をほかの track に先に載せていると、その instance の読み方を引き継ぎ、途切れが残る。残した instance も途切れた sample を持つので、その track の kit を消した後に別の snippet を選ぶまで続く。
- 残した instance も host の instance の1つなので、`uapmd.sequencer.getInstanceIds()` には出る。
