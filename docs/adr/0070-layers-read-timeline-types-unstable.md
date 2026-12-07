# ADR 0070: 層は timeline の型を crate `timeline-view` からそのまま読み、型は安定させない

- 状態: 採用
- 決定者: user（層は timeline の型をそのまま読み、本体が plain な形へ詰め替える glue を作らないこと・timeline の型は安定させず、uapmd が変わったら型とそれを読む層をすぐ直すこと・作者以外が書いた DLL が型の変更で壊れたらその DLL の作者が直すこと・app に残すのは 0068 の口3つ（uapmd を読む口・uapmd へ書く指示の口・app 自身の物を渡す口）だけにし、それ以外の層の処理を pane ごとの crate へ寄せること・event-list 用の crate を足すこと・0052 の「egui に依存させない」を crate でなく編集の核の module の単位で守ること）。型の置き場所を新しい crate `timeline-view` にしたこと・層の crate が `repl-extension-api` に依存することは AI の設計
- 関連: [0052](0052-step-sequencer-layers.md)（step sequencer の層）、[0062](0062-pattern-song-in-memory-rendered-to-timeline.md)、[0067](0067-pane-code-in-pane-dir-behind-thin-entries.md)（ペインの dir と薄い入口）、[0068](0068-dll-data-model-boundary-json-on-second-layer.md)（data model の口）

## 決定

1. 層（pattern-song・step-sequencer・event-list）は、timeline の snapshot と projection の型（`Snapshot`・`ClipData`・`View`・`Track`・`Clip`・`Event` など）を、本体が詰め替えずにそのまま読む。
2. この型は安定させない。uapmd が変わったら、型とそれを読む層を同じ変更で直す。作者以外が書いた DLL が型の変更で壊れたら、その DLL の作者が直す。
3. 型は workspace の crate `timeline-view` に置く。依存は `serde_json` だけにし、egui を描く部分（`src/timeline/paint.rs` など）と snapshot を uapmd から読む口は app に残す。
4. app に残すのは 0068 の口3つだけにする: uapmd を読む口（snapshot を作る所）、uapmd へ書く指示の口（JS の eval・timeline の編集の実行・transport・audition の発音）、app 自身の物を渡す口（i18n・egui の focus・`keybinds.toml`）。層の処理（JSON の解釈と組み立て・状態・書き戻しの差分計算・pane へ渡す一覧の組み立て）は pane ごとの crate `pattern-song`・`step-sequencer`・`event-list` に置く。
5. 層の crate は、pane へ渡す型（`api::Grid`・`clips::Event`・`PatternEntry` など）を作るために `repl-extension-api` に依存する。

## 理由

- 1・2: 0068 の data model の JSON の口とは別に、timeline を読む側にも固定した形を作ると、uapmd が変わるたびに型・詰め替え・層の3か所を直すことになる。README が頻繁な破壊的変更を宣言している実験段階なので、user は型を固定するコストより、壊れたら読む側が直す運用を選んだ。
- 3: `extension-api` に置くと、型を読むだけの層と test にまで eframe の link を持ち込む。また `extension-api` の型を変えると全 DLL の build し直しが要る（0069 の結果）ので、uapmd に合わせてすぐ変える型とは変える頻度が違う。名前は uapmd-host の `TimelineView` と型の中心の `View` から付けた。
- 4: 後で DLL の口を作るとき（0068 の決定4）に app から剥がす量を減らす。口の外の処理が app にあると、層を DLL にするたびに app の処理を1つずつ選り分けることになる。
- 5: pane へ渡す型を作るのは層の仕事で、app で詰め替えると glue が増える。`extension-api` は層の crate に依存しないので循環しない。

## 却下した案

- **層との間に JSON の固定した口を置く。** 理由1・2。data model の口（0068）と違い、timeline の形は uapmd が決めるので、固定しても uapmd の変更のたびに口が変わる。
- **本体が timeline を plain な形へ詰め替えて層に渡す。** 理由1・2。詰め替えの glue が型と層の間に3つめの直す場所を作る。
- **型を `extension-api` に置く。** 理由3。
- **event-list の処理を既存の `pattern-song` か `step-sequencer` に入れる。** どちらも event-list の物ではなく、責務が混ざる。

## 結果

- 層の計算と状態は crate の unit test で確かめ、pane の操作から音と表示までは app の E2E（0068 の結果）で確かめる。
- 層の crate は `repl-extension-api` を経て eframe を link する。そのため 0052 の決定1は、crate `step-sequencer` でなく編集の核の module（`cursor`・`edit`・`harmony`・`time`・`ump`）が egui を使わない、という約束にした。crate の単位で守るには `pane_model` の一部を app へ戻すことになり、決定4に逆らう。
- 複数の pane が共有する timeline の解釈（`src/gui/clip_panes.rs` の `tracks`・`notes`・`signatures` など）は app に残る。
- 層を DLL として差し替えることは、0068 の決定4のとおり2つめの層が来るまでできない。
