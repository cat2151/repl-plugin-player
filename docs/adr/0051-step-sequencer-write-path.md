# ADR 0051: Step sequencer の編集は UAPMD の履歴に載せ、再生中に切った音へ Note Off を送る

- 状態: 採用
- 決定者: user（uapmd の timeline の track の MIDI clip を step sequencer で編集すること、cat-smf-editor の仕様（Ctrl+Z で直前の編集を1回取り消す・loop 再生中に打ち込む）を再現すること）。書き込みの経路、鳴っている音の止め方、clip の長さの保ち方は AI の設計
- 関連: [0042](0042-arpeggiator-as-timeline-clip.md)、[0050](0050-event-list-edits-on-uapmd-history.md)

## 決定

- 1回の編集（toggle・伸縮・ドラッグ1回）を、`sequencer.beginCompound` と `endCompound` で囲んだ `timeline.removeUmpEvent`（添字の大きい順）と `timeline.addUmpEvent` にする。Undo は `sequencer.undo()`。Event List（0050）と同じ経路である。
- 再生中の編集で、再生位置にかかっていた音、または再生位置から 0.1 秒先までに頭がある音が消えるか、終わりがその範囲より前へ縮んだときは、その音高の Note Off を track の instrument へ直接送る。loop の終わりをまたぐ範囲は loop の頭へ折り返して数える。
- 編集する clip の終わりの tick に UMP の NOOP を1つ置き、末尾の音を消しても clip が縮まないようにする。

## 理由

- 3つの候補を loop 再生中に試した（48 kHz・120 BPM・1小節の loop、Init Saw の plugin 入力を観測）。どれも、再生位置より後ろに置いた音は同じ周回で、前に置いた音と伸ばした音は次の周回で鳴り、project の保存と読み込みで残った。違いは Undo と鳴りっぱなしの音だった。
  - `addUmpEvent`/`removeUmpEvent`＋compound: 1編集が `undo` 1回で戻る。鳴っている音を消すか、終わりを再生位置より前へ縮めると、その音の Note Off が来ず、次の周回でも押されたまま残った。
  - `timeline.replaceMidiClip`（0042 の shim）: 置き換えのたびに flush するので音は残らない。履歴に載らず、`undo` は置き換えより前の状態（音を置く前の clip）まで戻った。
  - `repl.pianoRoll`: `cut` は1回の `undo` で戻るが、鳴っている音を `cut` すると音が残った。JS からは音を置くことも伸ばすこともできない。
- 1つ目に、切った音高の Note Off を送る処理を足すと、同じ試験で押されたままの音が無くなり、Undo はそのまま効いた。`undo` で鳴っている音が消えたときは、Note Off を足さなくても音は残らなかった。
- 報告される再生位置より先の音も plugin に届いていることがある。頭の 13〜29 ms 前に消した音が押されたまま残った（48 kHz・1024 frames の block）。届いたかどうかは JS から分からないので、0.1 秒先までに頭がある音にも Note Off を送る。届いていない音への Note Off は、同じ音高・channel の別の音が鳴っていない限り何も止めない。
- `replaceMidiClipContent` は clip を content の最後の event の位置まで縮める（音を1つ置いた空の clip が 96000 から 12001 samples になった）。clip の終わりに NOOP を置くと、clip の音を全部消しても長さが保たれ、NOOP は保存と読み込みで残った。step sequencer は表示小節を含む clip を編集対象にするので、末尾の音を消すと後ろの小節が編集できなくなる。

## 却下した案

- `timeline.replaceMidiClip` で clip を丸ごと置き換える。Undo が効かない。0050 と同じ理由である。
- 置き換えの shim に履歴を載せる native を足す。C++ を足すうえ、flush が track の他の鳴っている音も切る。
- 編集のたびに track を flush する native を足す。同じく他の音を切り、C++ が要る。
- pane の中に編集前の event 列を控えて Undo する。UAPMD の Undo と別の履歴になり、cell の変更と順序が食い違う（0050）。

## 結果

- 再生中の編集の瞬間、消した音・縮めた音は Note Off で止まる。同じ track の他の音は切れない。
- step sequencer で編集した clip には、終わりに NOOP が1つ入る。
