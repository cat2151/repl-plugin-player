# ADR 0086: Track Overview は timeline 表示と別の pane にし、クリックの意味は app 側の1か所で決める

- 状態: 採用
- 決定者: user（全トラックの一覧を cat-smf-editor の Track Overview と同様の見た目で付けること・今の timeline 表示に引きずられず疎結合で変えやすく作ること・新しい pane にすること・帯のクリックでその小節の頭から全トラックを鳴らすこと・クリックの動作を選べるようにするのは今後の別の機能と合わせて追々にすること）。pane と app の境界の形・cat 側の部品を写す判断・音符の描き方は AI の設計
- 関連: [0067](0067-pane-code-in-pane-dir-behind-thin-entries.md)（置き場所）、[0069](0069-extension-update-exit-and-tracks.md)（`Frame.tracks`）、[0056](0056-timeline-heavy-part-kept-by-revision.md)（大きい曲の規模）

## 決定

1. 全トラックの一覧は `builtin/track-overview` の pane として、今の timeline 表示とは別に置く。pane が読むのは `Frame.tracks` だけで、Pattern Song・Step Sequencer・Event List の型を使わない。足りなかった拍子・曲の終わり・plugin の名前・Song の色の順・clip の名前は `Frame.tracks` の field として足す。
2. pane が app に返すのは、どこがクリックされたかという事実だけ（`tracks::Click` の `Measure { track, beat }` と `Minimap { beat }`。`Tracks::clicks` に積む）。それで何をするかは app 側の `Editor::track_click` 1つが決める。今は、小節はその頭から、minimap は再生中だけその拍から、Event List と同じ `clips::Request::Play` で鳴らす。
3. cat-smf-editor の Track Overview の部品は crate として共有せず、数値と描き方を写す。
4. 帯と minimap の音符は、音符ごとの shape でなく、clip ごと（minimap は全体で1つ）の mesh の四角として描く。1 px より細い辺は 1 px にし、その分だけ薄くする。

## 理由

- 1: user の要件は「今の timeline 表示に引きずられず、自由に変えやすく」。timeline 表示を広げると、その表示の投影（ADR 0056）と編集の操作に縛られる。読む物を `Frame.tracks` に限れば、Song や Step Sequencer の型が変わっても pane は変わらない。
- 2: クリックの動作は、user が今後の別の機能と合わせて選べるようにすると決めている。pane が「再生」を返すと意味が DLL に固定され、後で変えるときに DLL・`extension-api`・app の3か所に手が入る。事実を返せば、変えるのは `track_click` だけで済む。設定の入れ物や enum は、選ぶ機能を作るときまで作らない。
- 3: cat 側の部品は `App` と `Loaded`（SMF の文書）に結び付いていて、切り出すと cat 側の設計を変えることになる。
- 4: 16 トラック・48000 event の曲で、pane を開いたことで増える 1 frame の時間を headless の frame で測ると、音符ごとの shape では曲全体まで縮めたとき 5.8 ms あり、増えた分は shape の数（約 3 万）に比例していた。mesh にすると 2.8 ms（停止中・追いかけ中は 2.0 ms）になった。

## 却下した案

- **今の timeline 表示に一覧の機能を足す。** 理由1。
- **pane が `clips::Request::Play` を返す。** 理由2。クリックの意味が「再生」に固定される。
- **1 px より細い音符を、同じ音高で 1 px 以内に続くものとまとめて描く。** 同じ音高の音が数 px おきにしか来ない曲では、まとまらず shape の数が減らなかった（上の曲で測って変化なし）。
- **minimap を画像（texture）にして曲が変わったときだけ描き直す。** mesh で目安に収まったので、曲の変化の検知と texture の管理を持たない。

## 結果

- クリックの動作を選べるようにするときは、`Editor::track_click` に選んだ動作を渡す形にする。pane と `tracks::Click` は変えない。
- mesh には anti-aliasing が無いので、音符の縁は shape のときより硬い。
- 描画の test と E2E は、mesh の四角を1つずつの塗った四角として読む（`track_overview_regression/reading.rs` の `flatten`）。
