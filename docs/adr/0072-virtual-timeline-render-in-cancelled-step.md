# ADR 0072: 仮想 timeline は、取り消す履歴 step の中の一時 track を UAPMD の track render で書き出す

- 状態: 採用
- 決定者: user（MIDI や切り刻んだ wav を、user の timeline・track 一覧・再生位置を変えずに plugin へ通して音声にすること、生 drum と切り刻んだ wav を混ざらない別々の buffer に render すること）。手段の選択は AI の設計
- 関連: [0016](0016-track-freeze-for-listening.md)（freeze が同じ track render を使う）

## 決定

1. render は UAPMD の既存 instance の track render（`beginOfflineTrackRender` / `renderOfflineTrackStep` / `finishOfflineTrackRender`、freeze と同じ経路）を `uapmd-host/track_render_api.hpp` の `render.begin`・`render.step`・`render.finish` で script から1 step ずつ進める。
2. render する track は、`uapmd.sequencer.beginCompound` で開いた履歴 step の中で足し（track・instrument・effect・MIDI clip）、render の後に `cancelCompound` で step ごと取り消す。
3. track の上での tempo は SMF clip が持つ tempo で決め、timeline の tempo（`uapmd.timeline.setTempo`）は変えない。UAPMD は SMF の tempo を project 全体の master track に足すので、履歴 step を開いた時の tempo map を `uapmd-host/render_tempo.hpp` が控え、step を取り消すまでは `timeline.tempoMap` と timeline の `view` がそれを返し、他の track の MIDI clip の長さもそれで決め直す。
4. plugin の読込が終わるのを待つ代わりに、MIDI の最初の Note On から 20ms が全部 0 の render を捨てて render し直す（上限 20 秒）。その 20ms を描けた時点で、途中の render を見て判定し、全部 0 ならそこで取り消して始め直す。
5. render の job は UI thread の task として1 tick に 50ms ずつ進め、script は完了を cell の中で待たず、完了を見る task から続き（timeline への配置など）を呼ぶ。
6. 続けて行う render は、`repl.render.start` の `next(result)` が返す options で、同じ step・同じ track の上で行う。次の setup の前に clip を外し、effect は接続を外して bypass し、instance は残す。instrument は output へ直につなぎ、次の setup が同じ plugin ならそのまま使う。全部の render の後に1回だけ取り消す。

## 理由

- `cancelCompound` は step の中で走った変更を逆順に全部戻し、履歴に何も残さない。track 一覧・clip・plugin instance・履歴の状態が render の前と同じに戻ることを、一時 track に kit と TONE3000 を載せて確かめた。
- track render は既存の track と instance をそのまま使うので、plugin の生成・state の読込を render 用に別に持たなくてよい。
- `setTempo` は `cancelCompound` で戻らない。SMF から置いた MIDI clip は、timeline の tempo が 100 でも 120 でも SMF の tempo で鳴った。
- 3: 控えないと、別の tempo を持つ SMF の render の間だけ小節の位置がずれて Step Sequencer が error になり、他の track の clip も render の tempo で縮む。
- 4: TONE3000 は model の読込が終わったことを外に出さない。読込直後の render は先頭 210ms が 0 になり、2回目の render で鳴った。最後まで描いてから捨てると、2 秒の phrase で約 0.8 秒を無駄に描いていた。
- 6: drum の render と slice の render はどちらも sforzando を使い、生成は1回 0.5〜0.6 秒 UI thread を止める。kit の instance に sfz の state を読ませると 30〜50ms で済み、結果の音は作り直したときと同じだった（10 kHz 以下の spectrogram の相関 0.9996 以上。作り直し同士も同じ値）。
- 6: 履歴 step の中で plugin を消すと、取り消しのときに履歴が消した plugin を作り直す（`uapmd` の `recordPluginInstanceLifecycle`）。effect を消さずに接続だけ外すのはそのため。接続の無い plugin も render の中で処理され（TONE3000 で 1 step 約 11ms）、bypass すると slice の render 全体が約 30ms になった。
- 5: cell は1回の呼び出しで評価されるので、cell の中で待つと job の tick の間にも frame が描かれず、snippet 全体（4〜8 秒）が1回の止まりになった。1 tick 50ms では frame の間隔が約 75ms になり、render の速さは cell の中で回し続けたときに近い。

## 却下した案

- **一時 track を普通に足して `removeTrack` で消す。** track 一覧は戻るが、足した操作と消した操作が undo の履歴に積まれる。
- **render の clip を master track に tempo を足さずに置く。** 音符は clip 自身の tempo で鳴らせるが、plugin に渡る tempo が master track の物になり、tempo に同期する effect の音が変わる。
- **別の `SequencerEngine` を立てる。** 再生中でも render できるが、plugin instance・catalog・device 設定を二重に持つことになる。
- **project 全体の offline render（`renderOfflineProject`）。** 全 track を混ぜて書くので、1 track だけを鳴らすには他の track の mute を変える必要がある。
- **freeze の policy を一時 track に立てる。** freeze の状態と cache が project 側に残り、終わりを知るのに freeze の状態を見張ることになる。
- **render の前に決まった時間（3 秒など）待つ。** 読込の速い plugin でも毎回待ち、遅い plugin では足りない。
- **`repl.render.start` に完了の callback を足す。** 完了を見る task は script の側で組み立てられるので、API を広げずに済む。`next` は完了の通知ではなく、取り消す前の track で次の render を始めるためのもので、script の側では組み立てられない（完了を見た時には step が取り消されている）。
- **render の track と instance を making をまたいで持ち続ける。** 一時 track を step の外に残すことになり、user の track 一覧が変わる。読んだ sample だけは、track に載せない instance で持ち続ける（[0088](0088-drum-kit-samples-read-whole-and-held.md)）。
- **次の setup で前の effect を消して置き換える。** 取り消しのときに消した effect が作り直される（TONE3000 なら生成と model の読込）。

## 結果

- render の間、UAPMD は realtime の音声 callback を止める。track render は再生中には始められないので、再生中の loop は render の前に止まる。
- 履歴 step を開けないとき（別の step が開いている）は render できない。
- TONE3000 は state を読んだ直後に model を非同期で読むので、その間の render は無音になる（決定4で render し直す）。
- 最初の Note On で鳴らない音色（音の立ち上がりが 20ms より遅い等）は、20 秒 render し直したあと失敗する。
- render は C++ の結果を1つだけ持つので、同時に1つしか走らない。
- plugin の生成と state の読込（`setup` の中）は、それぞれ1回の呼び出しで UI thread を止める（sforzando の生成で 0.5〜0.9 秒）。
- `render.finish` は plugin の state を begin の時に戻さない（`patches/uapmd/render-skip-restore`）。finish の後は一時 track ごと取り消すか、次の begin が state を取り直すので、戻した state は使われない。TONE3000 は戻すときも手放すときも UI thread で約 0.3〜0.4 秒待つので、取り直しの finish ではその待ちが消え、完了した render では `cancelCompound` の後の frame へ移る。
- 生成中の UI thread の止まりは約 2 秒ぶん残る（sforzando の生成 約 0.5 秒は CLAP の決まりで main thread から外せない、作り直し完了時の TONE3000 の破棄待ち 約 0.37 秒、snippet 実行前の editor の構文色付けと uapmd の待ち 約 0.3〜0.4 秒）。筋は悪いが、user の判断で対処を後回しにした。
- 続きは task の中で走るので、そこで投げた error は cell の結果ではなく定期実行の error として出る。
- `next` で続けた render では、前の render の effect が最後の取り消しまで track に残り、破棄の待ち（TONE3000 で約 0.3〜0.4 秒）は最後の取り消しで1回だけ払う。
- `next` の setup が instrument を別の plugin に替えると、前の instrument は消され、取り消しのときに作り直される。`try-amen-break` は kit が sampler と同じ plugin のときだけ `next` で続け、違うときは render を2回に分ける。
