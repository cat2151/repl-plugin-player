# ADR 0076: 音符の編集は走っている render を取り消して通し、編集した小節を1回鳴らしてから作り直し、result の clip は undo の履歴に残さない

- 状態: 採用
- 決定者: user（Step Sequencer の編集ごとに作り直すこと・編集したらすぐ加工前の drum で1小節だけ鳴らし、鳴り終わってから作り直して result の loop に戻すこと・続けて編集したら小節の頭から鳴らし直すこと）。編集と render がぶつかったときの優先と、result を履歴から外すことは AI の設計
- 関連: [0072](0072-virtual-timeline-render-in-cancelled-step.md)（render が開いたままにする履歴 step）、[0051](0051-step-sequencer-write-path.md)・[0050](0050-event-list-edits-on-uapmd-history.md)（編集は履歴の 1 step）

## 決定

1. Step Sequencer と Event List の編集と undo は、書く前に `repl.render.cancel()` を呼ぶ。Step Sequencer は clip と tempo map を読む前に呼び、取り消した後の状態を読んで編集を決める。走っている render はその場で一時 track ごと取り消され、job は error でなく `cancelled` で終わる。render の外で開かれた履歴 step は閉じず、編集は error になる。
2. render を取り消された側（`builtin/lib/breakbeat.js` の `latest`）は、作り直しを頼まれて待っている物が無ければ自分で作り直す。編集した小節を鳴らしている間は、その終わりに任せる。
3. 取り消しと編集の完了を待つ間は `control.processEvents` だけを回し、`repl.tasks` を走らせない。
4. 作り直した result の clip は、UAPMD の `Internal` の origin で置いて外す（`timeline.addAudioClip` の `history:false` と `timeline.removePreviewClip`）。履歴から外すのは自分が置いた clip だけで、track に元からあった clip と plugin を外す操作は履歴に残す。
5. amen break の snippet は、drum pattern の編集を見つけたら、pane に出ている小節を pattern の track の上で transport で1回鳴らし、終わったら（止められたときも）作り直す。鳴らす前に、走っている render と待っている作り直しを取り消す。
6. 小節の終わりは task が playhead を見て決め、`timeline.setLoop` で小節の最後の 1/32 秒を loop にしておく（`builtin/lib/transport.js` の `playOnce`）。

## 理由

- UAPMD は履歴 step が開いている間の `beginCompound` を拒むので、render の間の編集は失われる。編集のたびに作り直すと、続けて打ち込んだ次の音がほぼ必ずそこに当たる。取り消される render は、編集で古くなる pattern の物である。
- 2: render を取り消した編集が、その render の元の pattern の物とは限らない（別の track の編集や undo）。編集の有無だけを見て作り直すと、その場合に result が置かれず、render の前に止めた loop も戻らない。
- 3: task を走らせると、render の終わりを見た task が、編集の step が閉じる前に次の render の step を開こうとする。
- 4: result の置き換えを履歴に積むと、音を置いた後の `Ctrl+Z` は音でなく result の clip を消す。
- 4: 履歴に「足した」と残っている clip を履歴の外で消すと、後の undo が無い clip を消そうとする。
- 5: render は realtime の音声を止めるので、鳴らしながらは作り直せない。pattern の clip は result の後ろの小節にあるので、その小節を演奏すれば result と混ざらず、track にある kit がそのまま鳴る。
- 6: transport は終わりの位置を持たず、task が気づくのは終わりを過ぎた後なので、loop が無いと次の小節の頭の音が鳴る。前の loop（result の範囲）を残すと、その後ろにある小節の演奏は result の頭へ折り返す。

## 却下した案

- **render が終わるまで編集を待たせる。** 音を置いてから見えるまで、最大で render 1回ぶん（約 1 秒）遅れる。
- **編集を溜めて render の後で当てる。** 溜めた編集を重ねた表示を pane が別に持つことになる。
- **Step Sequencer の `loop` の操作で小節を鳴らす。** pane の Loop が点き、止めるのも鳴らし直すのも入り切りになる。
- **result の置き換えを直前の編集と同じ履歴 step にまとめる。** 作り直しは編集の約 1.5 秒後に終わるので、その間 step を開いたままにすると次の編集が入らない。

## 結果

- 編集した音が result に入るのは、1小節と作り直しの分だけ遅れる。
- 音を置くと、Step Sequencer の試聴の単音が先に鳴り、小節の頭はその後の audio block から始まる（ADR 0033 の待ち）。
- 別の script が走らせている render も、音符の編集で取り消される。演奏パッドを閉じるときと app の終了でも、track を外す前に取り消す。終了では task も先に全部やめる。
- result の clip は undo で消せない。消すには track の clip を外す。
