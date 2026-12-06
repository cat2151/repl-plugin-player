# ADR 0068: 層の data model の口だけを JSON の固定した口にし、2つめの層が来たときに作る

- 状態: 採用
- 決定者: user（DLL を差し替えると機能が data model までまるごと差し替わる形を、密結合を段階的に剥がして目指すこと・最終的に本体には uapmd の timeline の演奏 core と audio plugin への access core などだけが残り、残りは JSON の口の向こうに出る姿を目指すこと・ABI を固定するのは data model の口だけにし、GUI の口は 0011 のままにすること・口の形式を JSON だけにすること・口を作るのは 2つめの層が来たとき（0067 の決定2のまま）にすること）。ホストは JSON を運ぶだけで中身を解釈しないこと・保存するときの置き場所・本体に残す物の線引き・層を JS でも書けることは AI の設計
- 関連: [0007](0007-gui-extensions-as-dll.md)、[0042](0042-arpeggiator-as-timeline-clip.md)（具体例）、[0011](0011-extensions-cloned-into-workspace.md)（GUI の口）、[0014](0014-loop-in-project-archive.md)、[0062](0062-pattern-song-in-memory-rendered-to-timeline.md)（Pattern と Song を保存しない）、[0067](0067-pane-code-in-pane-dir-behind-thin-entries.md)（目標と口を作る時期）

## 決定

1. DLL と本体の境界のうち、ABI を固定するのは data model の口だけにする。GUI の口は 0011 のまま（同じ workspace で build し、`egui::Ui` と Rust の型を直接渡す）。
2. data model の口の形式は JSON だけにする。MessagePack などの2つめの形式を足さない。
3. 口を通る JSON は2種類に分ける。
   - 書き込みの指示（「この clip をこの音列に差し替える」）。語彙（track・clip・note）は本体が決め、本体が中身を読んで実行する。
   - 層の data model（arpeggiator ならコード進行・type・音価など）。本体は層の名前と JSON の塊を組にして、保存・読込・undo の控え・script への受け渡しで運ぶだけにし、中身を読まない。中身を解釈するのはその層だけにする。
4. 口を作るのは、data model を持つ2つめの層が来たとき（0067 の決定2）。それまでは今の口で作れる物（ビジュアライザ、evolve の別アルゴリズムの DLL）を先に作る。
5. 層の data model を保存するときは uapmdz の extensions に置き、読めない DLL のデータは中身を開かずにそのまま保つ。
6. 本体に残すのは、本体が中身を解釈する物か、頻度が高い物だけにする: uapmd の timeline の演奏、audio plugin への access、dock・DLL の読込・`repl.*` の受付、`Frame` と音声、GUI の口（`egui::Ui`）。作曲の構造（Pattern・Song・step sequencer・arpeggiator・生成系）は層が持つ。
7. 層は DLL でも JS でもよい。JS の層は `__replCall` の JSON で本体と話し、DLL の層はそれに egui で描く GUI が付いた物とする。

## 理由

- 1: ABI を固定する価値が出るのは、DLL を別々に build・配布するときから。全部を同じ workspace で build している間は、固定のコストだけが先に来る（ETC）。GUI の口は `egui::Ui` を受け取るので、もともと完全には固定できない。uapmd の addin も、今の段階では ABI を約束せず同じ build に組み込み、版付きの ABI は先の段階で定める予定である（`../uapmd` の `277aa854` の `docs/uapmd-addin-core/ADDIN_ARCHITECTURE.md`）。
- 2: JS・evolve の DLL・uapmdz の境界はすでに JSON で、形式を増やさないほうが単純（KISS）。`repl.*` は UI thread で同期して走るので、変換は編集ごとの低い頻度に限り、frame ごとに全体を変換しない。
- 3: ホストが中身を解釈する物は、ホストが知っている形に縛られる。uapmd の graph provider は、保存データの入れ物をホストが選ぶので、ホストの知らない data model を DLL が持てない。
- 4: 口を実装が1つのうちに決めると、2つめで外れやすい（0067）。ビジュアライザは `Frame` を読んで描くだけで timeline に書かないので、今の口で作れる。
- 5: uapmd も addin のデータについて「読めない物は開かずに保つ」としているので、uapmd-app で開いて保存し直しても層のデータが消えない。
- 3・6・7 の具体例は arpeggiator（[0042](0042-arpeggiator-as-timeline-clip.md)）。処理は `snippets/builtin/lib/arpeggiator.js` だけにあり、本体とは汎用の `timeline.replaceMidiClip`・`repl.ui.*` で話すので、書き込みの指示はすでに JSON の口になっている。設定は JS と pane の中にしかなく本体に渡していないので、project を開き直すと clip は残るが設定が消えて再編集できず、設定の変更は undo で戻らない。層の data model を運ぶ口を1つ足せば、これを層ごとに作らずに全部の層で埋められる。
- 6: `Frame` と音声は frame・block ごとに流れるので、JSON に変換すると重すぎる。timeline は uapmd 自身の data model で、本体が演奏のために解釈する。

## 却下した案

- **DLL 全体の ABI を今固定する（GUI の口も含めて 0011 を置き換える）。** 理由1。`egui::Ui` を直接渡せなくなり、今の DLL を書き直すことになる。
- **メモリ上は MessagePack、保存は JSON。** 理由2。
- **Pattern と Song の data model を今から段階的に口の形へ移す。** 理由4。
- **uapmd の graph provider の形（ホストが入れ物の型を決め、DLL がそれを埋める）。** 理由3。

## 結果

- 0067 の決定1の目標に届くまで、data model は app の側に残る（0062・0067）。
- 層の data model の保存は、口ができるまで無い（0062）。
- 層の処理を本体から取り除いても、層の E2E の test（GUI を動かすので本体の Rust に置く。DLL は `test = false`）と、snippet・拡張の一覧に並ぶ1行（0067 の決定5と同じ扱い）は本体に残る。
