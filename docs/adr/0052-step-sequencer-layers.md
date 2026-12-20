# ADR 0052: Step sequencer は編集の核・pane の状態・DLL の描画に分け、key・マウス・JS が同じ操作を通る

- 状態: 採用
- 決定者: user（cat-smf-editor の melody step grid を再現すること、画面操作のテストは高くつくので各操作を JS から headless で行える薄い口を置くこと、層を「編集の核 crate / app の状態と操作 / DLL の描画」に分けて key・マウス・JS の3経路を同じ操作に通すこと、JS の口を `repl.stepSequencer.select/do/state` の3つにすること、表示小節・行の絞り込み・zoom を pane ごとに layout と一緒に保存すること、drum pattern の行を kit の音と pattern に既にある音だけにして名前を出し、その間は絞り込みの切り替えを効かなくすること）。層ごとの置き場所と受け渡しの形は AI の設計
- 関連: [0007](0007-gui-extensions-as-dll.md)、[0032](0032-keybinds-in-repo-file.md)、[0040](0040-pane-inputs-kept-by-place.md)、[0051](0051-step-sequencer-write-path.md)、cat-smf-editor の ADR 0021

## 決定

- 編集の核は workspace の crate `step-sequencer` の module（`cursor`・`edit`・`harmony`・`time`・`ump`）に置き、これらの module は egui も UAPMD も使わない。crate としては、同じ crate の `pane_model` が `repl-extension-api` を経て eframe を link する（0070）。小節と step、マスの判定、置く・消す・伸縮・連続入力・長さのドラッグ、和声と行、cursor の行選びを持つ。入力は clip の UMP event 列・拍子・clip 先頭の拍と1拍あたりの clip tick・和声で、編集の結果は「消す event と足す event」で返す。どの公開関数も画面の座標やキーを引数に取らない。
- pane ごとの状態（track・小節・cursor・絞り込み・zoom・A/B・Loop・Solo・エラー）は、crate `step-sequencer` の `pane_model` が control thread に instance 名で持つ。GUI の pane が無くても作る。
- 操作は1つの入口 `repl.stepSequencer.do(instance, action)` を通る。Rust は状態を変えて、clip への書き込み・Note Off・試聴・loop・solo を effects として返し、JS が既存の UAPMD と repl の API で実行する。key は app が `keybinds.toml` から action 名に変え、マウスは DLL が action にして app へ返し、どちらも同じ `do` を評価する。
- DLL は grid・toolbar・zoom バーの描画と、マウスから action への変換だけを持つ。ドラッグ中の途中経過も app が持ち、DLL は書き換えるだけにする。
- 行は、script が `select`・`openExtension` の `notes`（`[[pitch, 名前], …]`）で並べ替えられる。渡した音と clip にある音が行になり、和声の濃淡・黒鍵・主音の線は描かない。pane が別の track を見ると捨て、layout には保存しない。
- 表示小節・絞り込み・zoom は、track と一緒に pane の入力（0040）として保存する。`openExtension` に渡した小節は保存した小節より優先する。

## 理由

- cat-smf-editor の ADR 0021 は、各音名を1レーンに書く方式や tie 印へ後で切り替えられることを user の条件にし、どの層も画面の行やキーを引数に取らない3層に分けて満たした。同じ分け方なら、配置を足すだけで切り替えられる。
- `repl.ui` は CLI と automation では使えない。状態を GUI の pane や DLL に置くと、headless の JS から操作も観測もできない。
- 3経路が同じ入口を通るので、編集の挙動は crate の単体テストと JS の E2E で確かめ、GUI のテストは「入力から action への対応」と描画だけを見ればよい。
- 書き込み・Undo・loop・solo の経路は既存の JS API にある（0051）。effects を JS で実行すれば、Rust から UAPMD を呼ぶ native を足さずに済む。
- key を repo のファイルに置くのは 0032 の決定である。DLL が key を読むと、`keybinds.toml` の重複検査とヒントの表示が届かない。
- `notes` を track が変わると捨てるのは、ある track の kit の音の名前が、別の track の音に付いて見えるためである。
- 0040 の入力は配置と一組で配置履歴にも入るので、そこに小節・絞り込み・zoom を足せば、user が求めた「layout と一緒に保存」と履歴のプレビューが同じ規則で動く。

## 却下した案

- **app が track に載っている kit を見て、行を自分で決める。** 普通の track に kit を載せた使い方の行まで変わり、どの音を並べるかという snippet の選択が app に入る。
- **状態を DLL に持つ。** DLL は GUI の frame の中でしか動かず、headless の口を作れない。
- **key を DLL が読む（Event List の方式）。** 上の 0032 の理由。
- **描画のたびに `repl.stepSequencer.state` を評価する。** 描画に要る grid は GUI が読んだ timeline と状態から Rust で作れるので、frame ごとに JS を評価しない。
- **小節・絞り込み・zoom を pane の入力とは別のファイルに保存する。** 配置履歴の候補を選んだときに、入力と食い違う。

## 結果

- step sequencer の各操作は、GUI の無い `--script` でも GUI と同じ結果になる。
- 1レーン型や tie 印は、核の配置と action を足して作れる。
- 再起動すると、pane は保存した track・小節・絞り込み・zoom で開く。`config.toml` の `pane_inputs` に小節を書いたペインは、ファイルを読むたびにその小節へ戻る。
