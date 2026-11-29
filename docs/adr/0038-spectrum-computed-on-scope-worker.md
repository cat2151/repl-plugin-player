# ADR 0038: スペクトラムは scope の worker で計算し、DLL は描くだけにする

- 状態: 採用
- 決定者: user（スペクトラムアナライザーを cat-plugin-player を参照して実装すること。オシロスコープの DLL を参考にし、複数ペインを置けること。スニペットを用意すること）。FFT を置く場所と DLL へ渡すデータの形は AI の設計
- 関連: [0036](0036-scope-panes-address-graph-endpoints.md)

## 決定

- 入力ごとの scope worker が全 sample を 4096 点の窓に積み、1/30 秒ごと（[0041](0041-scope-worker-paces-device-bursts.md)）に両 channel の dBFS を bin ごとに publish する。sample の連番が飛んだら窓と表示を捨てる。cat-plugin-player の `shared/spectrum.rs` と同じ計算である。
- `AudioPane` は波形と並べて最新のスペクトラム（bins と sample rate）を渡す。`builtin/spectrum` は入力の選択と描画だけを持ち、入力の選択肢・購読・複数ペインはオシロスコープと共通の仕組みを使う。同じ入力を選んだオシロスコープとスペクトラムは1つの購読を共有する。

## 比較した案

DLL が FFT を持つ案は、DLL が描画のたびに受け取るのが最新の波形窓（4周期分、A4 で約 440 sample）だけなので、4096 点の連続した窓を作れない。連続した生 sample を DLL へ渡すには、描画の間に来た sample をすべて貯めて渡す口が要り、FFT もペインごと・フレームごとに重複する。

## 適用範囲

オシロスコープだけを開いた入力でも FFT は回る（4096 点 × 2 channel を 1/30 秒ごと）。
