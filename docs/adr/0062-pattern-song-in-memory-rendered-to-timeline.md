# ADR 0062: pattern と Song は cat-smf-editor の形でメモリに持ち、timeline へ書き出して鳴らす

- 状態: 採用（UX 検証のための構成。検証結果に応じて作り直す前提）
- 決定者: user（cat-smf-editor の pattern・Song の作曲ワークフローを導入すること、Pattern list と Song を新しい pane にし Pattern list から Song へドロップできること、data model を cat-smf-editor と同じにすること、Scene と project 保存を後回しにして保存しない作曲ワークフローの UX 検証を優先すること、下の決定 1〜4 と 6 を選んだこと、「＋」で C4 を置き、「＋」とクリックで step sequencer を追従させること）。5・7〜9 は AI の設計
- 関連: [0014](0014-loop-in-project-archive.md)、[0042](0042-arpeggiator-as-timeline-clip.md)、[0050](0050-event-list-edits-on-uapmd-history.md)、[0051](0051-step-sequencer-write-path.md)、[0057](0057-timeline-heavy-part-read-by-changed-clip.md)、cat-smf-editor の ADR 0018（Pattern／Scene／Song）

## 決定

1. cat-smf-editor の型の形（音色入れ物・pattern・lane・placement、u64 の安定 ID、小節番号の位置、`meters`）をこの repo の Rust に写して、メモリ上の正本にする。pattern の中身は tick と UMP の列で持つ。cat-smf-editor の crate への依存も、共有 crate の切り出しもしない。
2. pattern をクリックすると、その入れ物の track に試聴の loop clip を置く。中身は既存の Event List・step sequencer でその clip を編集し、変更を pattern の中身へ書き戻して、Song に置いた先の clip を作り直す。
3. Song が timeline に作った clip の ID だけをアプリが控え、作り直すときはそれだけを外す。Song が作っていない clip は残り、一緒に鳴る。
4. pattern list の「＋」で、選んだ track（= 入れ物）に、先頭の step に C4 を1つ置いた1小節の pattern を作り、そのまま試聴 clip を開く。「＋」でも pattern のクリックでも、開いている step sequencer はその track の1小節目を表示する。
5. Pattern list と Song の pane は、`Extension` の flag と `Frame` の field を1つ（`pattern_song`）共有する。pane は action を積むだけで、app が描画の後に受け取り、timeline へは JS を1回 `control.eval` して書く（step sequencer と同じ経路。0051）。
6. pattern を試聴している間は Song が作った clip を timeline から外し、Song の再生で戻す。Song の再生は試聴 clip も外す。
7. 書き戻しのきっかけは timeline の読み込みとし、試聴 clip の `Arc<ClipData>` が前回と `ptr_eq` で違えば中身を作り直し、pattern と違うときだけ差し替える。Song の clip にも広げた（[0065](0065-song-clip-edits-written-back-to-pattern.md)）。
8. 試聴 clip と Song の clip は、pattern の長さの tick に NOOP（`words: [0]`）を置いて終える。
9. Song の clip の位置と長さは、timeline の今の tempo と sample rate から Rust で sample にして渡す。Song が timeline に載っている間に配置か tempo が変わると、その場で書き直す。

## 理由

- user は、まずこの構成で素早く UX を検証し、その結果に応じてアーキテクチャを変える、と判断して 1〜4 を選んだ。どれも変更範囲が最小の案である。
- cat-smf-editor の正本は SMF の `Music` で、pattern の中身は入れ物 track の MIDI event、識別と配置は専用 meta である。この repo の正本は UAPMD の timeline で、clip は自分の中身を持ち、中身を共有する仕組みが無い。本体の変更を置いた先すべてへ反映するには、正本を timeline の外に持ち、clip はそこから作るしかない。
- 既存の editor は UAPMD の clip を履歴付きで編集する（0050・0051）。試聴 clip を編集対象にすれば、pattern 専用の editor を作らずに済む。
- timeline には、snippet（`play`・アルペジエーター）が置く clip もある。Song の書き出しで timeline 全体を消すと、session 内のそれらの clip が消える。
- 5: 2つの pane は同じ `Collection` を読み、action も同じ app 側の処理へ行くので、flag を分けても受け取る側が同じになる。Pattern list から Song へのドラッグは、同じ DLL の pane 同士なら egui の payload がそのまま届くので、DLL に共有の static を置かない。
- 6: cat-smf-editor の「候補をクリックしたらその pattern だけを聴く」と揃える。試聴の loop と Song の clip が同じ track で重なって鳴らないようにする。
- 7: UAPMD は step sequencer・Event List の編集と undo/redo のどれにも clipId 付きの通知を出し、読み込みは中身の変わった clip だけ `Arc` を作り直す（0057）ので、新しい通知や polling が要らない。project の全読み直しでも `Arc` は作り直されるので、中身の比較で空振りを捨てる。
- 8: step sequencer と Event List の書き込みは clip を最後の event まで縮める（0051）。NOOP が無いと、音を置いた後に小節の後半が clip の外になり編集できなくなる。

## 却下した案

- **cat-smf-editor の crate に path で依存し、`Music` をメモリ上の正本にする。** cat-smf-editor の検証をそのまま使えるが、型が SMF の `Music` に密着していて依存も大きく、eframe の版を揃えることから始まる。
- **cat-smf-editor から共有 crate を切り出す。** 兄弟 repo に大きな変更が入る。project 保存に取り組むときに改めて検討する。
- **Song を鳴らす間、timeline を丸ごと書き出し先にする。** cat-smf-editor の「選んだ配置だけを展開する」とは揃うが、session 内の既存 clip が消える。

## 結果

- pattern と Song はアプリを閉じると消える。project 保存（UAPMD の archive）には、Song を書き出した clip だけが入る。
- Scene はまだ無い。
- 試聴 clip の作成も UAPMD の履歴に入るので、Undo を重ねると試聴 clip が消えて試聴が終わる。
- step sequencer は表示小節を丸ごと含む最初の clip を編集するので、試聴する track の先頭の小節に先に置かれた clip があると、試聴 clip でなくそちらが編集される。pattern 専用の Pattern Sequencer は clip を ID で選ぶ（[0085](0085-pattern-sequencer-edits-pattern-by-clip-id.md)）。
