# ADR 0090: browser で選んだ音色だけに auto gain を掛け、大きい音は下げる

- 状態: 採用（目標の peak -12 dBFS は try pad と同じ暫定値）
- 決定者: user（音色を選んだ track にだけ、try pad の auto gain を掛けること。全 track には掛けないこと）。大きい音も下げること、基準の取り方、パッドと別の一覧にすることは AI の設計
- 関連: [ADR 0028](0028-performance-pad-isolated-peak-gain.md)（測り方）、[ADR 0025](0025-evolve-loudness-trim-and-limiter.md)、[ADR 0087](0087-console8-one-shared-submix-in-master.md)（track の音量を測って揃える機能）

## 決定

- 掛けるのは `lib/patch.js` の `change` と `browse` で選んだ音色の instance だけ。`use` など、script が名前で指定した音色には掛けない。
- 基準は、その音色を選んでから鳴った一番大きい peak。小さい音色は上げ、大きい音色は下げる。選ぶたびに測り直す。
- browser を閉じても掛けたままにする。
- パッドとは別の一覧（`repl.audio.setPatchAutoGain`）で持つ。どちらかがあれば master の limiter も働く。

## 理由

- try pad の処理は上げるだけなので、loop で鳴らした20音色では一番うるさい音色が -6 LUFS のまま残り、音量の幅（10〜90 percentile）は 13.1 dB から 9.5 dB にしか縮まなかった。下げも入れると、16音色で 5.4 dB、最大 -17 LUFS になった。
- 発音ごとに基準を取り直すと、loop の弱い音符や kit の hi-hat が、強い音と同じ大きさになる。
- script が指定した音色は、velocity と `setVolume` で決めた音量のまま鳴るべきである。
- 閉じたときに外すと、音量が跳ぶ。

## 却下した案

- **全 track に掛ける。** track どうしのバランスと、Console 8 の on と off の比較が変わる。
- **try pad も大きい音を下げる。** パッドの音が変わる。
- **パッドの一覧に足す。** パッドを閉じたときや auto gain の checkbox を外したときに、選んだ音色の補正も消える。
- **`../cat-plugin-player/shared/auto_gain.rs` を使う。** 同じ役目の処理が app の中に2つできる。

## 結果

- browser が書いた `patch.use` の cell を新しい session で実行すると、補正なしの音量で鳴る。
- 一度大きな音が鳴ると、その音色を選び直すまで、それを基準にした小さめの音量が続く。
