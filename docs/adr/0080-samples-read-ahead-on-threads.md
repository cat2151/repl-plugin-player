# ADR 0080: sforzando の大きい音色は、読み込む前に sample の file を別 thread で読んでおく

- 状態: 採用。1 file につき先頭 256KB と末尾 64KB、8 thread は暫定値
- 決定者: user（patch select で約10秒待たされるのを直すこと）。先読みの方式、待つ間は前の音色で鳴らすこと、直せない残りをそのまま残すことは AI の設計
- 関連: [ADR 0021](0021-patch-state-in-process.md)、[ADR 0001](0001-patch-browse-by-plugin-state.md)

## 決定と理由

sforzando は `stateLoad` の中で、音色の sample を1個ずつ開く。`stateLoad` は CLAP の決まりで UI thread でしか呼べず、sample が HDD にあって OS の file cache に無いと、2635 個の音色で約 22 秒 UI が止まる。file が cache にあれば約 3.7 秒で済む。

- **sample の file を先に複数の thread で読み、cache に載せてから `stateLoad` する。** sforzando の中は変えられないが、待ちの大半は disk なので、先に読むだけで2回目と同じ速さになる。
- **読むのは先頭と末尾だけ。** 末尾を読まないと、2回目より約3割遅い。
- **先読みは `patchJob` の worker と、音色を track の instance に入れる直前の2か所で行う。** 待てる所（演奏パッド、browser の選択）は `patchJob` の終わりを待ってから読み込み、その間も UI の task と演奏は続く。戻る前に読み終える必要のある `patch.use` は、UI を止めたまま先読みを待つ。どちらも同じ関数を通るので、呼び出し側は sforzando かどうかを知らなくてよい。
- **先読みの失敗は error にしない。** 読めない file の扱いは plugin が決める。
- **sample の一覧は `cmrt_server_config::sfz_sample_files` から取る。** 音色の catalog を作る走査と同じもので、sfz の解釈を二重に持たない。

## 却下した案

- **sample の多い音色を抽選から外す。** user が選べる音色が減る。browser から選んだときの待ちも残る。
- **読んだ音色を覚えて、2度目の先読みを省く。** file cache がいつ消えるかは分からず、cache にある file の先読みは 2635 個で約 0.12 秒しかかからない。
- **sforzando 用の instance を別 process に置く。** UI は止まらなくなるが、track の音声をその process から受け取る仕組みが要る。

## 結果と制限

file が cache にある状態の `stateLoad`（sample の多い音色で約 1.3〜3.7 秒）は残り、その間は UI が止まる。`$` の変数で書かれた sample の参照は一覧に入らないので、先読みされない。
