# ADR 0087: Console 8 のサブミックスは、サブミックス用の track を作らず、Master の中に共通のものを1つ置く

- 状態: 採用（試聴前。user が on と off を聴き比べて不採用にしたら、この欄を「却下」に書き換える）
- 決定者: user（Drum と Synth を独立した track のまま使い、Airwindows Console 8 を試すこと。独立したサブミックスを複数作らず、Master の中に共通サブミックスを1つ置くこと。小さく始めるためにこの構成を選んだ。外したときの音量を当てたときの RMS に自動で揃えること。on と off を cell の `consoleOn` の書き換えで切り替える・揃えるのは track の volume で行う・6種を effect のカタログの名前で選ぶ、の AI 提案を承認）。段を Master の DAG のどこに置くか、もう一度当てても重ねないこと、失敗したら巻き戻すことは AI の設計
- 関連: [0046](0046-project-signal-flow-pane.md)（Signal Flow が読む実効ルーティング）、[0025](0025-evolve-loudness-trim-and-limiter.md)（音量を追わずに固定する）、[0073](0073-buffer-preview-added-at-master-hook.md)（試聴の音を足す位置）

## 決定

1. Channel の段（`Console8ChannelIn`・`Console8ChannelOut`）は各 track の DAG に置き、音源の直後と track の effect の後ろに挟む。Sub と Buss の段は Master の DAG に置き、track の出力が Master の入力で合流した後ろに `Console8SubIn → Console8SubOut → Console8BussIn → 既存の Master FX → Console8BussOut` と直列に並べる。サブミックスは Master の中の1つだけで、サブミックス用の track は作らない。
2. 当てる・外す・測る処理は `snippets/builtin/lib/console8.js` に置き、既存の repl・uapmd の API だけで組む。新しい API も UAPMD の補修も足さない。
3. 外したときは6種を取り除き、当てたときに on と off で1回ずつ測った master の RMS の差を、両 track の volume に同じだけ掛ける。当てたときは両 track の volume を unity に戻す。測った値は固定し、鳴っている間は追わない。

## 理由

- 1: UAPMD の本流では、track の出力の送り先は Master の入力 bus か main mix bus しか選べない。`../uapmd` の `OutputRoutingExtension.hpp` の `TrackOutputRoutingTargetType` は `DISABLED`・`MASTER_INPUT_BUS`・`MAIN_MIX_BUS` の3つだけで、`TrackRoutingManager.cpp` の `resolveEffectiveTrackOutputBusRoutingTargetUncached` と `trackOutputBusRoutingTargetImpl` もこのどれかに解決する（`421d850a` で確認）。通常の track を送り先にする target が無いので、独立したサブミックス track を作るには UAPMD の補修が要る。ADR 0046 の Signal Flow も、この出力 bus ごとの実効ルーティングを読んで Master・main mix への線を描いている。一方 Master は DAG に変えられ、その中なら既存の接続編集の API で合流の後ろに段を置ける。
- 3: Master の後ろで level を揃えると、`Console8BussOut` の後ろに処理が入る。track の volume なら Console 8 の外で済む。

## 却下した案

- **Drum と Synth を1つの通常 track にまとめ、その track の DAG の中で合流させる。** 2つの音源と Sub を同じ track に置いた試験形では接続と読み戻しが一致したが、user は Drum と Synth を独立した track のまま使うことを求めた。
- **UAPMD の本流の出力 routing で、各 track をサブミックス用の track へ送る（複数のサブミックス・入れ子も含む）。** 理由1。送り先に通常の track を選べない。
- **外したときの音量を、Master の後ろに足した level で揃える。** 理由3。
- **鳴っている間に meter を見て volume を追う。** ADR 0025 が却下した方式で、JS に音声のリアルタイム処理を持たせることになる。

## 結果

- 再検討の条件: UAPMD の本流で、任意の track を主出力の送り先にできるようになったら、サブミックス用の track を作る案を見直す。Master の中に置けるバス構成一般（Sub を複数・並列のバス）が成り立つかは確かめていない。
- UAPMD は Master の graph の後ろで出力全体に `std::tanh` の soft clip を掛ける（`SequencerEngine.cpp`、native では常に有効）。「`Console8BussOut` の後ろに何も挟まない」はこの分だけ満たせず、外すには UAPMD の補修が要る。
- 試聴の音（ADR 0073）は Master の出力 hook で足されるので、Console 8 を通らない。
- 揃えた音量は当てたときの曲と音色で測った値なので、曲や音色を変えたら当て直すまで揃わない。
