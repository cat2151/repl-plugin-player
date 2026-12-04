# ADR 0055: velocity の要る note-on は `repl.midi.note` から送る

- 状態: 採用
- 決定者: user（velocity を送れない note-on はありえないので、その誤りを直すこと。Event List の試聴は着いた行の velocity で鳴らすこと）。送る口の形は AI の設計
- 関連: [0049](0049-event-list-requests-in-clip-pane.md)

## 決定

このアプリが velocity・channel を指定して鳴らす音は、`repl.midi.note({instanceId, note, velocity, on, channel?, group?})` 1つから送る。これは `uapmd-host` の `midi.note`（MIDI 2.0 の Note On/Off を `enqueueUmp` で即時に送る）の薄い包みで、Event List の試聴と Step Sequencer の試聴が共に使う。Event List の `Request::Audition` は音ごとの `NoteOn { group, channel, key, velocity }` を運ぶ。

UAPMD の `uapmd.sequencer.sendNoteOn`/`sendNoteOff` は残し、velocity の要らない用途（停止時の note-off、test の固定音）に使う。

## 理由

UAPMD の `sendNoteOn` は velocity と channel を取らない便利関数で、JS からも引数が2つしか届かない。velocity を送れる UMP の口は既に `midi.note` として host にあり、送り先と時刻（即時）は `sendNoteOn` と同じなので、包むだけで済む。

## 却下した案

- UAPMD の `sendNoteOn` に velocity・channel の引数を足す補修。上流の公開 API の形を変えることになり、補修を外すと引数が黙って捨てられる元の挙動に戻る。
- 試聴専用の host API を新しく足す。`midi.note` と同じ UMP を組む口が2つになる。

## 結果

`sendNoteOn` に第3引数を渡しても捨てられる。velocity が要る所で `sendNoteOn` を使うと、既定の強さ（0xF800）で鳴る。
