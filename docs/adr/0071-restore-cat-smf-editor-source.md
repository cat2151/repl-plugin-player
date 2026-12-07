# ADR 0071: 同梱した編集用 SMF から pattern・Scene・Song と歌唱を復元する

- 状態: 採用
- 決定者: user（編集用 SMF のバイナリを同梱し、演奏用 MIDI クリップが変わったらエラーを示して復元を止める）。照合の単位と歌唱の配置は AI の設計。
- 関連: [0047](0047-project-patch-references.md)、[0059](0059-voicevox-phrase-as-audio-clip.md)、[0062](0062-pattern-song-in-memory-rendered-to-timeline.md)、[cat-smf-editor ADR 0023](../../../cat-smf-editor/docs/adr/0023-uapmd-project-import.md)

## 背景と決定

パッチ参照を導入した際は、ノードの永続 ID で選択名を戻せたため、編集用 SMF の同梱を見送った。pattern・Scene・Song と歌唱を repl へ持ち運ぶには、演奏用クリップへの展開で失われる配置や歌詞が必要になる。cat-smf-editor は編集用 SMF をバイナリのまま UAPMD の拡張に同梱する。repl では、同じ拡張に記録したトラックの対応を使って編集情報を復元する。書き出しと読込でトラックの分割規則を再現する必要がなくなる。

同梱 SMF は書き出し時点の譜面を表すため、repl が MIDI クリップを編集して保存した後は古くなる。クリップファイルのバイト列で照合すると、未編集の再保存でも UAPMD が SMF を MIDI 2.0 クリップに変換し、クリップ名を加えるため一致しなかった。照合には UAPMD が読み込んだ MIDI イベント列とクリップの配置を使い、再保存で加わる名前は除く。現行の演奏用クリップとの照合に失敗したら、ロードエラーを示し、拡張からの復元を止める。

歌唱は cat-smf-editor の再生と同じフレーム譜面を拡張に収める。Song と Scene の展開、同時発音から歌う音の選択、歌詞の扱いを repl に重ねて実装すると、両アプリで歌う譜面がずれるためである。repl は既存の VOICEVOX 合成で WAV を生成して空のトラックへ置く。楽器のあるトラックで音声クリップの出力が得られなかった例があり、歌うコンテナの楽器レイヤーは書き出し時に消音する。

## 結果

Scene は Pattern list から試聴でき、Song 内の Scene 配置は pattern の並びとして編集できる。歌声は書き出し時点の Song に対応する音声クリップなので、repl 内の pattern 編集や Scene の試聴に合わせた歌声の再生成は行わない。保存した WAV 参照は通常の音声クリップとして扱い、同じ位置に同じ WAV を重ねない。
