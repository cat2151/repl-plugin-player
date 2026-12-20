# ADR 0073: buffer の試聴は、host の master の出力 hook で Rust が buffer を足して鳴らす

- 状態: 採用
- 決定者: user（drum から breakbeat を作る各段の成果物を pane で可視化し、クリックで音を鳴らして試聴できること。試聴と loop が重なって鳴るのを不安定と報告し、「音源は同時に1つ」の案を承認）。鳴らす手段の選択は AI の設計
- 関連: [0072](0072-virtual-timeline-render-in-cancelled-step.md)（buffer を作る仮想 timeline）、[0068](0068-dll-data-model-boundary-json-on-second-layer.md)（pane は buffer の bytes を受け取り自分で読む）

## 決定

1. `uapmd_host.dll` の master の出力 hook（`repl_capture_scope(-2, ...)`、pad gain と同じ所）から、Rust の callback（`repl_set_preview_callback` で登録）を呼び、試聴中の WAV buffer を master の出力へ足す。
2. 試聴は同時に1つだけにし、新しい試聴は前の試聴を置き換える。buffer の rate と device の rate が違えば線形補間で合わせる。
3. 音源は同時に1つ。試聴の入口（`repl.buffers.preview`。pane のクリックもこれを呼ぶ）は再生中なら transport を止め、loop を始める script（`play-loop.js`、amen break の `place`）は `repl.buffers.stopPreview` で試聴を止めてから再生する。
   hook は engine が有効な間だけ回るので、試聴の入口は engine を有効にしてから試聴を始める。
4. 足すのは pad gain と scope の tap より前なので、試聴の音は `repl.test.recordWav` の録音に入る。
5. buffer を作り直している間（`repl.buffers.making()`）は、pane のクリックは試聴せず、`play-loop.js` は何もしない。作り直しの render は始めに transport を止めるので、その最中に始めた再生は render の途中で UAPMD に拒まれ（`Track freezing cannot start during playback`）、作り直しが失敗する。
   作り直しの最中に snippet を選び直したときは、前の作り直しの終わりを待ち、待った中の最後の1つを作る（`lib/breakbeat.js` の `latest`）。
   受け付けないことは pane の枠の色で示す: 作り直しの間は全段の枠を薄い色にし、作り直しが始まってから put し直されていない buffer の段は中身を描かず灰色の枠と名前だけにする（user が承認した案）。put し直されたかは、作り直しの開始時の buffer（`Arc`）と同じものが残っているかで Rust の store が判定する。

## 理由

- master の hook は、engine が有効なら transport が止まっていても block ごとに回る（停止中に `repl.test.recordWav` で1秒に 48128 frames 録れた。engine が止まっている間は 0 frames）。transport・timeline・track に触れずに鳴らせる。
- C++ 側は callback の登録1つと呼び出し1行で済み、buffer の読み・再生位置・補間は Rust に置ける（AGENTS.md の C++ の責務）。
- 録音に入るので、試聴が鳴ったことを headless の E2E で数値で確かめられる。

## 却下した案

- **一時 track に audio clip を置いて transport で鳴らす。** 再生位置・loop・track 一覧を変え、user の曲の再生と衝突する。ADR 0072 の一時 track は render 中に realtime の音声を止めるので、試聴には使えない。
- **別の音声出力（OS の音声 API を Rust から直接開く）。** device の選択と rate を host と二重に持つ。
- **試聴は transport を動かさず、曲と重ねて鳴らす。** user が「重なって鳴る」を不安定と報告した。曲を流しながら素材を聴き比べる使い方は捨てた。
- **作り直しの最中の試聴・再生を受け付けて、作り直しが終わってから鳴らす。** 押してから鳴るまでが作り直しの長さ（数秒）だけずれ、その間に別の操作をすると何が鳴るか分からない。
- **作り直しの最中の snippet の選び直しも受け付けない。** 選び直す前に書き換えた snippet の内容が黙って捨てられる。
- **作り直しの開始時の buffer を pane（DLL）が最初の描画で控える。** script は `setMaking(true)` と同じ eval の中で最初の buffer を put するので、pane が描く頃にはもう置き換わっていて、その段が作り直しの終わりまで灰色のままになる。

## 結果

- 試聴の音量は buffer のまま（gain なし）。
- audio callback は lock を待たない（`try_lock` に失敗した block は試聴を足さない）。試聴を切り替えた直後の1 block が欠けることがある。
