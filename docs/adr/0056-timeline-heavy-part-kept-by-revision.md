# ADR 0056: timeline の重い部分は project の revision を鍵に控える

- 状態: 採用
- 決定者: user（event の多い project で UI が止まるのを直すこと。作りの選択は AI に任せた）。鍵と共有の形は AI の設計
- 関連: [0048](0048-event-list-rows-in-clip-pane.md)・[0050](0050-event-list-edits-on-uapmd-history.md)・[0051](0051-step-sequencer-write-path.md)

## 決定

100 ms ごとの timeline の読み込み（`Control::read_snapshot`）は、軽い部分（`src/timeline-read.js` の transport・track・clip の一覧）と project の revision だけを読む。重い部分（`uapmd-host` の `TimelineView::read` の `view` と、`src/timeline-midi.js` の clip ごとの MIDI）は、鍵 `(revision, projectLoads, sampleRate)` が動いたときと、控えに無い MIDI clip が現れたときだけ読み、`Arc` で次の読み込みまで共有する（`timeline::Snapshot`）。

毎 frame の投影（`timeline::snapshot::Projected`）と step sequencer の pane の context は、作った元（重い部分の世代と、軽い部分のうち使う物）が変わったときだけ作り直す。再生中に動く transport の位置と evolve の gain は、投影を作り直さずに毎回入れ直す。

## 理由

重い部分は event 数に比例し、16 track・48000 event の曲では1回の読み込みに約 250 ms かかった。停止中でも 100 ms ごとに読み直していたので、何も触っていなくても UI が周期的に止まっていた。

`view` か MIDI が変わる編集は、どの経路でも revision を動かす（event list・step sequencer・piano roll・arpeggiator・scale-snap の preview・undo/redo・SMF の取り込み・clip の追加削除・project の load を `uapmd_host.dll` に一時 listener を入れて確かめた）。revision の動かない tempo の設定・sample rate の変更では `view` も MIDI も変わらなかった。sample rate は実 device の変更を確かめられていないので、軽い部分にあり害の無い鍵として足している。

UAPMD の project を唯一の正本にする決定（ADR 0050・0051）はそのままにする。重い部分は控えであり、編集は今までどおり UAPMD へ書く。

## 却下した案

- 曲の model を Rust が持つ。user の script が uapmd API で直接書いた内容が Rust 側へ入らず、2つの model の同期が要る。止まりの原因は「読む量」ではなく「変わっていなくても読む」ことで、鍵で控えれば同じ性質になる。
- 毎回読むまま、組み立てや JSON 化を速くする。どれだけ速くしても event 数に比例する量が 100 ms ごとに残る。

## 結果

鍵が動いたときに重い部分のどこを読み直すかは [0057](0057-timeline-heavy-part-read-by-changed-clip.md)（中身が変わった clip だけ）。

投影や context の鍵に入れ忘れた入力があると、その入力だけが変わったときに古い表示が残る。`--e2e timeline-refresh` が、編集・tempo の変更・project の load の直後に、控えから描いた物と読み直して作った物が同じかを確かめる。
