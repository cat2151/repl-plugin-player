# ADR 0037: Note Flow の再生位置は timeline snapshot から外挿する

- 状態: 採用
- 決定者: user（オシロスコープと同じ DLL 構造で、プルダウンで選んだトラックの MIDI クリップを、中央を現在時刻として右から左へ流す演出寄りの表示にすること。複数ペインを置けること。スニペットで2トラックの用意から表示まで試せること）。再生位置の求め方と DLL へ渡すデータの形は AI の設計
- 関連: [0036](0036-scope-panes-address-graph-endpoints.md)、[0040](0040-pane-inputs-kept-by-place.md)

## 決定

- ホストは timeline snapshot を読んだ時刻を控え、描画のたびに「snapshot の再生位置 + 経過秒 × 再生位置での BPM」を DLL へ渡す。ループ終端を越えたらループ先頭へ巻き戻す。
- DLL へは選択中トラックの、mute されていない MIDI クリップのノートだけを拍単位で渡す。ループ中はループ内のノートを周期ごとに繰り返して描き、ループ外のノートは描かない。
- ペインの選択はセッション内ではトラック ID で持つ（起動をまたぐ保持は [0040](0040-pane-inputs-kept-by-place.md)）。スニペットは `repl.ui.openExtension` の input に `{trackId}` を渡して初期選択を決める。

## 比較した案

描画のたびに UAPMD から再生位置を読む案は、snapshot の JS 評価を UI thread で毎フレーム行うことになる。snapshot は 100ms ごとに読んでいるので、そのままでは表示が 10Hz でしか進まず、流れる表示がカクつく。DLL 側で前回の値から平滑化する案は、snapshot を読んだ時刻を DLL が知らないため、経過時間の基準が描画の時刻とずれる。

## 適用範囲

外挿は snapshot 時点のテンポを使うので、次の snapshot までにテンポ変化点を越えると、最大 100ms ぶん位置がずれ、次の snapshot で正しい位置に戻る。
