# ADR 0085: pattern は専用の Pattern Sequencer で全小節を1枚にして編集し、書く clip を小節でなく ID で選ぶ

- 状態: 採用（UX 検証のための構成。今の Step Sequencer との共通化は検証の後に決める）
- 決定者: user（今の Step Sequencer とは別に pattern 専用の step sequencer を作ること、小節送りを考えずに打ち込めること、入れ物を作ると C4 の pattern も一緒にできて鳴ること、全小節を横に並べて収まらなければ横スクロールすること、上の段を track と pattern の名前と行の絞り込みだけにすること、Song の再生中の編集は Song を止めずに全部の配置へ入れ、鳴っていない pattern の編集は試聴を始めること、key は Step Sequencer と同じにして使わない key は無反応にすること、`show-pattern-song`・`try-pattern-song` が新しい pane を開くこと、2つの step sequencer の共通化を UX 検証の後に回すこと）。pane が pattern だけを持つこと、書く clip を ID で選ぶこと、model を `pattern-song` crate に置くこと、JS の口を作らないことは AI の設計
- 関連: [0062](0062-pattern-song-in-memory-rendered-to-timeline.md)（pattern の正本と試聴 clip）、[0051](0051-step-sequencer-write-path.md)（step sequencer の書き込み経路）、[0052](0052-step-sequencer-layers.md)、[0064](0064-pattern-containers-as-tracks-with-one-instrument.md)、[0065](0065-song-clip-edits-written-back-to-pattern.md)、[0067](0067-pane-code-in-pane-dir-behind-thin-entries.md)

## 決定

1. pane `builtin/pattern-sequencer` を、今の Step Sequencer と別に足す。pane が持つのは「どの pattern を出しているか」だけで、track も小節も持たない。Pattern list・Song から pattern を開くと（`open_pattern`）、開いている全部の Pattern Sequencer がその pattern を出す。script が送った patterns（`repl.patternSong.replace`）も先頭の pattern を開く。
2. grid は正本の pattern から描く。pattern の `meters` から全小節の step を1つの `Measure` に並べ、`step_sequencer` crate の編集の核（`toggle`・`resize`・`draw` など）をそのまま使う。cursor・drag は小節の境目で止まらず、pattern の終わりを越えない。
3. 書く clip は ID で選ぶ。再生中なら、その pattern の試聴 clip、無ければ timeline にある Song・Scene のその pattern の clip。止まっていれば試聴を始めてその clip。書いた中身は 0062 の 7・0065 の書き戻しで pattern と他の配置へ戻る。
4. pane の状態と操作は `pattern_song::sequencer` の純粋な関数（`apply`）にし、key とマウスは同じ操作を通る。`Edit` は clip の event 列から作る（clip の終わりには NOOP があり、pattern の `events` と添字がずれる）。
5. 書き込みは 0051 と同じ手順（`repl.render.cancel()`、compound、終わりの NOOP、切った音の Note Off）を `src/pattern-sequencer.js` に持ち、`script-api.js` の `perform` は公開しない。
6. 入れ物（`+ Init Saw`・`+ Drum kit`）を作ると、行の `+` と同じ関数で C4 の pattern を作って開く。

## 理由

- 今の Step Sequencer は `track_id` と小節を持ち、その小節を丸ごと含む最初の clip を編集する。pattern を編集するには、試聴する track の1小節目を選び直し、2小節目は page 送りで出す必要があり、同じ track の先頭に別の clip があるとそちらを編集する。pattern を単位にした pane にすれば、小節と clip の位置を user が考えずに済む。
- 0062 は「試聴 clip を既存の editor で編集すれば pattern 専用の editor を作らずに済む」とした。pattern の編集を既存の editor に任せる形は Event List・Step Sequencer に残す。Pattern Sequencer は、その形では小節送りと先頭の clip の取り違えが消えないために、user が別に作ると決めた。
- 3: 小節の位置で clip を探すと、先頭にある snippet などの clip を拾う。試聴 clip と Song の clip の ID はどちらもアプリが控えているので（0062 の 3・6）、ID で選べば取り違えない。
- 4: pattern の正本は GUI にしか無いので、JS から pane を操作する口を作っても状態が揃わない。
- 2・5: user は2つの step sequencer の共通化を UX 検証の後に回したので、描画と書き込みの重複を許し、核だけを共有した。

## 却下した案

- **今の Step Sequencer に「pattern を出す」mode を足す。** track・小節・A/B・`Loop`・`Solo` の toolbar と、小節を単位にした選択がそのまま残り、どの mode で何が効くかの分岐が両方の pane に入る。user は別の pane を選んだ。
- **全小節を pane の幅に縮めて収める。** マスが小さくなりクリックしにくい。user は横スクロールを選んだ。
- **試聴 clip を track の先頭以外に置き、Step Sequencer にその小節を選ばせる。** 小節送りは残る。

## 結果

- Event List・Step Sequencer で試聴 clip を編集する経路も残る。先頭の小節に別の clip がある track では、Step Sequencer は今もそちらを編集する。
- 画面から作れる pattern は1小節だけなので、横スクロールが出るのは script や cat-smf-editor の project から来た2小節以上の pattern に限られる。
- 入れ物を作った直後の入れ物には pattern があるので `×` が出ない。pattern を消すと出る。
