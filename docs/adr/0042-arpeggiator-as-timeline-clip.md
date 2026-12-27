# ADR 0042: アルペジエーターは track の MIDI clip として timeline に置き、UAPMD の loop で鳴らす

- 状態: 採用
- 決定者: user（リズムにジッタが無いことを最優先にすること・timeline に反映して表示されること・realtime に変更できること・任意の track の既存音色で鳴らすこと・ビジュアライザで見えること・dock できる pane で操作すること・pane で選べる項目をその範囲に限ること・clip と UAPMD の loop で鳴らす D1 と、pane の変更をその場で clip に反映する D4 を承認したこと）。変更の反映に native 操作 `timeline.replaceMidiClip` を足すこと、BPM の変更で clip を作り直すこと、pane の `choice` widget と `repl.ui.poll` は AI の設計
- 関連: [0033](0033-play-loop-retrigger-by-stop-start.md)（再生中の stop・start）、[0036](0036-scope-panes-address-graph-endpoints.md)、[0037](0037-note-flow-extrapolates-playhead.md)、[0084](0084-realtime-arpeggiator-beside-timeline-clip.md)（変えても途切れない realtime 版）

## 決定

- `snippets/builtin/lib/arpeggiator.js` が pane の設定から音列（tick 480/beat）を作り、選んだ track の位置 0 に MIDI clip を1つ置いて `repl.timeline.setLoop` で loop 再生する。発音時刻は UAPMD sequencer の sample 時計が決め、JS は音列を作って clip を差し替えるだけで発音時計を持たない。
- 再生中の変更は `__replCall('timeline.replaceMidiClip', {trackId, clipId, events, durationSamples, removeClipIds})` で反映する。native（`uapmd-host/timeline_preview.hpp`）は track の処理状態の排他の中で、`removeClipIds` の clip を外し、clip の中身を語数・tick を問わず差し替えて長さを合わせ、再生中なら plugin の音を flush する。history には積まない。
- clip の tick → sample は clip を作ったときの tempo で決まるので、BPM の変更では新しい bpm の空の clip を作り、そこへ `replaceMidiClip` で音列を入れつつ旧 clip を `removeClipIds` で外す。playhead は samples のまま保ち、拍の位置は保たない。
- master track に tempo の clip がある（SMF の曲を置いた）project では、UAPMD はその tempo で全 MIDI clip を鳴らし、`uapmd.timeline.setTempo` の値は次に tempo を適用し直すまでしか残らない。このときアルペジオは曲の tempo で音列と長さを作り、pane の BPM は効かない（AI の設計。曲に合う拍で鳴ることを、pane の BPM どおりの速さより優先した）。
- 同じ tick では Note Off を Note On より先に並べる。UAPMD は同じ tick の event を並べ替えずに置いた順で配送する。
- pane は `repl.ui.show` の script pane に選択欄とコード進行 / MML の入力欄を置き、JS は `repl.ui.poll(id)` で選択値と確定した文字列を読む。script が初期値を渡し、開いている pane で以後の調整ができるようにする。

## 理由

- clip にすると、user の「timeline に反映して表示」「timeline 管理でジッタを防ぐ」を1つの仕組みで満たし、Note Flow（[0037](0037-note-flow-extrapolates-playhead.md)）も clip をそのまま表示できる。48kHz・16分・120 BPM で instrument の MIDI 入力に届いた Note On は grid との差が最大 2 sample（trace の量子化の範囲）で、loop の境界と再生中の差し替えでも同じだった。
- 別の clip を作って旧 clip を `removeClip` で外すと、旧 clip で鳴っていた音に Note Off が来ず stop まで鳴り続ける。既存の `timeline.updatePreviewMidi` は語数と tick を変えられず、音数・octave・type・音価・BPM の変更に使えない。差し替え・削除・flush を1回の排他でまとめると、鳴っていた音は止まり、次の grid の onset から新しい音列で鳴る。
- 拍の位置を保つ seek は再生中の stop・start（[0033](0033-play-loop-retrigger-by-stop-start.md)）を要し、途切れの元になる。BPM を変えた直後に1回だけ、旧と新の grid の間の長さの間隔が入ることを受け入れる。
- 既存の dock できる pane は plugin parameter に結ぶ widget だけで、`repl.ui.choices` は dock できない modal である。DLL 拡張を新設するより、`ui.show` に widget を1種足すほうが変更が小さい。
- 当初は user が指定した項目を選択欄にし、コード進行 / MML の文字列は script に置いた。user が実際に試した結果、pane で変更した設定は script 本文へ戻らず、文字列を編集するたびに script へ戻ると調整が分断された。そこで user は pane 上で文字列も確認・編集できるようにすることを選んだ。入力途中や無効な文字列で演奏が変わらないよう、確定できた値で clip を差し替える。

## 却下した案

- **`repl.sequence`（audio の sample clock で step を刻む native source）で鳴らす。** 同じく JS が発音時計を持たずに済み、ジッタも無いので採る価値はあるが、timeline に clip が出ず project 保存にも入らない。Note Flow で表示できず、user の「timeline に反映して表示」を満たさない。clip の再生がジッタの要件を満たしたので、表示用の clip との併用もしない。後に user が変更時の途切れを無くすことを選び、clip を置かない realtime 版を別の時計で並べた（[0084](0084-realtime-arpeggiator-beside-timeline-clip.md)）。
- **差し替えのたびに新しい clip を作り、旧 clip を `removeClip` で外す。** 旧 clip の音が鳴りっぱなしになる。
- **`updatePreviewMidi` で音だけ差し替える。** 語数と tick が固定で、変えられる項目が音高だけになる。
- **BPM の変更で同じ clip の tempo を書き換える。** `replaceMidiClipContent` は clip の tempo を引き継ぎ、`uapmd.timeline.setTempo` は表示用の状態を書くだけなので、tick の配置が変わらない。

## 結果

- pane の変更は次の grid の onset から鳴り、変更の瞬間に鳴っていた音は flush で切れる。
- アルペジオは timeline に clip として出て、Note Flow・Oscilloscope・Spectrum で見える。track に既にある他の clip は消さず、一緒に鳴る。
- BPM を変えた瞬間は拍の位置がずれる。
- flush の後に `removeClip` を別に呼ぶと、その間（数 ms）に旧 clip が新しい音を出す競合が理屈の上で残るので、旧 clip の削除は `removeClipIds` で同じ排他に入れる。
