# ADR 0057: timeline の重い部分は中身が変わった clip だけ読み直す

- 状態: 採用
- 決定者: user（event の多い project で編集1回に秒単位かかるのを直すこと。作りの選択は AI に任せた）。差分の取り方と全部読み直す条件は AI の設計
- 関連: [0056](0056-timeline-heavy-part-kept-by-revision.md)・[0050](0050-event-list-edits-on-uapmd-history.md)・[0051](0051-step-sequencer-write-path.md)

## 決定

ADR 0056 の鍵 `(revision, projectLoads, sampleRate)` が動いたとき、重い部分を全部でなく、中身が変わった MIDI clip だけ読み直す。

- `uapmd_host.dll` は session の開始時に UAPMD の project document event に listener を1つ登録し、ClipAdded・ClipRemoved・ClipChanged の clipId を集合で控える。`timeline-changes` がそれを返して空にする。
- Rust（`Control::read_snapshot`）は鍵が動いたら控えを受け取り、その clip だけの `view` の events と `src/timeline-midi.js` の MIDI を1回の `timeline-view` で読み、clip ごとの `Arc` の map（`timeline::snapshot::Heavy`）の該当 clip を差し替える。tempo map は読むたびに付け直す。
- 全部読み直すのは、project の load・close、clipId の無い clip の通知、`fullResyncRecommended` の付いた通知、`projectLoads` か `sampleRate` が動いたとき、軽い部分にあるのに控えにも通知にも無い MIDI clip があるとき。
- 軽い部分に無くなった clip は控えから捨てる（track の削除には clip の通知が来ない）。
- 投影と step sequencer の context は差分にせず、重い部分が新しくなれば今までどおり全部作り直す。

## 理由

重い部分の読み直しは全 clip ぶんで event 数に比例し、16 track・48000 event の曲では編集1回に約 0.9 s かかった。編集が触るのは1〜2個の clip なので、変わった clip が分かれば量は project 全体でなく編集した clip に比例する。

clip の中身が変わる経路（event list・step sequencer・piano roll・arpeggiator・scale-snap・undo/redo・SMF の取り込み・clip の追加削除）には、どれも clipId 付きの通知が来ることを listener で確かめた。undo/redo は ClipChanged でなく同じ clipId の ClipRemoved と ClipAdded で来るので、3種を区別せず「その clip を読み直す」に寄せた。compound の手は手の数だけ通知が来るので集合で重複を除く。

控えは読み直しの前に受け取る。受け取った後に起きた変更は revision を動かすので、次の読み込みで拾われる。

## 却下した案

- clip の通知を種類ごとに処理する（Removed で消し、Added で足し、Changed で直す）。undo が Removed と Added の組で来るため、順序の扱いが要るうえ、どれも「読み直す」で済む。
- 投影も clip 単位の差分にする。投影は 8 倍の曲で約 38 ms で、差分にすると作り直しの経路が2本になる。
- `MasterTrackChanged` を tempo map の合図に使う。clip の変更のたびに付いてくるので合図にならない。tempo map は安いので毎回読む。

## 結果

通知を取りこぼす経路があると、その clip だけ古い表示が残る。`--e2e timeline-refresh` が、note の追加・tempo の変更・undo・clip のある track の追加と削除・project の load の直後に、表示が新しくなることを確かめる（控えに clipId を入れない版で落ちる）。

track の mute・保存・plugin graph の変更は revision を動かすが、clip の通知が無いので重い部分は読まない。
