# ADR 0064: Pattern list の入れ物は、楽器を1つ載せた track として作り、空のものだけ消せる

- 状態: 採用（ドラムの入れ物の音源は仮の選択）
- 決定者: user（Init Saw の入れ物とドラムの入れ物を作れること、空の入れ物を消せること。作るボタンを Pattern list の track の行の下に置き文言を cat-smf-editor に合わせること、Init Saw は Surge XT の `Init Saw.fxp`・ドラムは cat-smf-editor と同じ音源にすること、作成・削除は JS ファイル1つを `control.eval` で呼び repl API を足さないこと、「空」は pattern も timeline の clip も無い track とすること、の AI 提案を承認）。ドラムの音源に sforzando の Drum kit を選んだこと、`×` の判定を app に置いたことは AI の設計
- 関連: [0062](0062-pattern-song-in-memory-rendered-to-timeline.md)

## 決定

1. 入れ物を作るボタン（`+ Init Saw`・`+ Drum kit`）は、track を末尾に1つ足し、その track に楽器を1つ載せる。入れ物は ADR 0062 のとおり track そのもので、別の入れ物の型を持たない。作った track には、行の `+` と同じ C4 の pattern を1つ作って試聴する（user の決定: 入れ物を作るたびに手で pattern を作らずに済ませる）。作成に失敗したら pattern は作らない。
2. 入れ物の種類ごとの音源（format・plugin・patch）は `src/pattern-container.js` の表に置き、Rust は種類の名前だけを渡す。
3. ドラムの入れ物は sforzando に `Free Sounds/Programs/DSF/Mind Game.sfz` を載せる（cat-smf-editor の Drum kit の既定と同じ）。
4. `×` は、pattern が1つも無く、timeline の投影に clip が無く、Pattern list の行が2本以上あるときだけ出す。判定は app が行い、拡張 pane には `×` を出す track id の一覧だけを渡す。
5. track を消すときは、先に track の plugin を全部 dispose し、それが終わってから `removeTrack` する。

## 理由

- 当アプリの track の楽器は1つの plugin で、note を plugin 間で振り分ける仕組みが無い。cat-smf-editor の Drums（Surge XT 4 layer に GM の note を振り分ける）を写すにはその仕組みが要る。
- Drum kit の Mind Game は、pattern の `+` が作る C4 でも鳴る。CR-909 は C4 で鳴らなかった。
- 音源の表を JS に置くと、音源を変えるのに build が要らない。
- timeline の clip は app の投影だけが持つ。拡張 pane へ clip を渡すと pane の入力が増える。
- clip のある track を消せると、snippet が置いた clip を巻き込んで消す。
- UAPMD は、生きている plugin を持つ track の削除を `running` のまま終わらせない。

## 却下した案

- **cat-smf-editor の Drums（Surge XT の 4 layer）を写す。** note を楽器ごとに振り分ける仕組みを新しく作ることになり、入れ物の作成の範囲を超える。
- **repl API に入れ物の作成・削除を足す。** 既存の `addTrack`・`removeTrack`・`patch.use` を JS で組み立てれば足りる（`AGENTS.md`「API追加」）。
- **cat-smf-editor のように、同じ種類に空の入れ物があれば作るボタンを出さない。** 空の入れ物は `×` で消せるので、ボタンは常に出す。

## 結果

- `+ Drum kit` は sforzando と kit の読み込みが UI thread で走り、画面が1秒弱止まる。
- ドラムの入れ物の pattern も、melody の step sequencer で編集する。
- 入れ物の作成・削除は Undo で戻せない。
