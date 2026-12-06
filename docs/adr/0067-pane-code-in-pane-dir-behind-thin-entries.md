# ADR 0067: pane 固有のコードは pane の dir に置き、core には薄い入口だけを置く

- 状態: 採用
- 決定者: user（最終的には DLL を差し替えると GUI と data model がまるごと差し替わる形を目指すこと・今は build 時間を優先して test を持つ crate を増やさないこと・各 pane を Song と同じく、core には薄い入口だけを置き本体を pane の dir へ移す形にすること・層の共通の口の設計を時期尚早として浅い変更にとどめること）。置き場を `src/gui/<pane>/` にすること・入口として残す物の線引き・層の共通の口を2つめの層まで決めないことは AI の設計
- 関連: [0007](0007-gui-extensions-as-dll.md)（DLL の口と `test = false`）、[0011](0011-extensions-cloned-into-workspace.md)、[0052](0052-step-sequencer-layers.md)（編集の結果をデータで返す核の crate）、[0062](0062-pattern-song-in-memory-rendered-to-timeline.md)

## 決定

1. 目標: DLL を差し替えると、pane の GUI と、その pane が uapmd の timeline の上に重ねる data model がまるごと差し替わる。
2. 今の DLL は `Frame` を受け取って描くだけで timeline に書けない（0007）ので、data model は app の側に置く。DLL と core の間に data model の口（層が timeline への書き込みをデータで返し、core が実行する形）を作るのは、2つめの層が来たときにする。
3. test を持つ crate を今より増やさない。data model を test のために別 crate へ切り出さず、app の crate に置いてそこで test する。
4. pane 固有のコード（app 側の処理・script API の受付・E2E と DLL の描画の test）は `src/gui/<pane>/` に置く。core に置くのは、pane の root の module が開く入口の呼び出し（frame ごと・timeline を読んだ後・pane の描画・script API の振り分け）だけにする。
5. 全 pane で共通の仕組みに pane が1行ずつ並ぶ物は core に残す: キー定義の enum（`keybinds/command.rs`）、pane 名の定数、`Frame` の field、`extension-api` の型。
6. pane の dir が dock の E2E 用部品（`dock::harness` など）を借りるときは、公開範囲を `pub(in crate::gui)` まで広げる。

## 理由

- 1: user の方向（0007 の前提「core 以外のほぼ大部分を差し替えられる部品にする」）を、data model まで広げた。Song とまったく違う層に差し替える可能性がある。
- 2: 口を実装が1つのうちに決めると、2つめの層で外れやすい。0052 の核の crate が先例になる。
- 3: 理由は 0007 と同じ（test の crate が増えると test の build が増え、手元のイテレーションが遅くなる）。
- 4: 層ごとに置くと、Song は app の6か所の dir に散り、差し替えるときに app の約10ファイルを触ることになっていた。`src/gui/` の下に置けば `Editor` の非公開 field に今のまま触れる。
- 5: これらは pane を足すたびに1行足す共通の仕組みで、pane へ分けると仕組みのほうが割れる。

## 却下した案

- **層ごとの置き場（GUI・E2E・DLL の test・script API を、それぞれ種類別の dir に置く）。** 理由4。
- **data model を crate に切り出し、層の共通の trait を今作る。** 理由2・3。
- **test を DLL の crate へ移す。** DLL は `test = false`（0007）なので走らない。

## 結果

- Song（`src/gui/pattern_song/`）を、この形の先例にする。
- 決定1の目標に届くには、決定2の口が要る。
