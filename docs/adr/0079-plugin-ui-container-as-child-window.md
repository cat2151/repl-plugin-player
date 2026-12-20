# ADR 0079: plugin の UI は、container を pane のある窓の子窓にして表示する

- 状態: 採用
- 決定者: user（show UI を pane としてドッキング・タブ化し、ほかのタブへ切り替えて隠せるようにすること・まず本体の外の窓に出し、窓の button で本体のタブに入れること・menu や dialog を開く間とタブを drag する間は plugin の画面を一時的に隠すこと）。子窓にする方式・host と Rust の分担・隠し方・題名の番号は AI の設計
- 関連: [0006](0006-dock-with-egui-tiles.md)（pane と OS window）

## 決定

- host は plugin ごとに container（plugin の画面を入れる native の窓）を作り、画面には出さない。Rust が container を `WS_CHILD` にして、pane のある窓（本体か本体の外の OS window）へ `SetParent` し、pane の矩形に合わせて位置・見せる範囲・表示を決める。plugin 自身の窓には触らない。
- どの plugin の pane があるかは host の「表示中の UI」の一覧が決め、置き場所は layout が決める。タブと OS window の × は `hideUI`。配置には保存しない。
- その frame で描かれなかった pane（タブの裏・畳んだ pane）の container は隠すだけで、`hideUI` は呼ばない。
- egui の menu・popup と重なる間、dialog が開いている間、タブを drag している間は container を隠す。
- 窓が壊れる frame のうちに、container を本体の子へ移す。
- egui が押された frame と、container を隠す・移すときに、キー入力先が plugin の中なら `SetFocus` でその窓へ戻す。
- JS の API は増やさない。GUI の無い `--script`・`--automation` では独立した窓のまま。

## 理由

- 本体の移動・最小化・切り取り・前後関係を OS に任せられ、毎 frame 追いかける処理が要らない。本体を動かす間のずれは 0px だった。
- container を挟めば、親を変えても plugin へ知らせる必要が無く、同じ画面のまま行き来できる。
- 「隠れている」と「閉じた」を分けないと、タブの裏に回った pane が一覧から消えてタブが無くなる。
- Win32 は親の窓を壊すと子窓も壊す。container が残っていると、plugin の画面が plugin の知らないうちに消える。
- winit はクリックされた子窓からキー入力先を取り戻さず、Windows は隠した子窓にも入力先を残す。戻さないと、plugin を触った後にエディタへ文字が打てない。

## 却下した案

- **枠なしの別窓を pane の上に重ねて追従させる。** 本体を動かす間に最大 20px ずれ、plugin をクリックすると本体の外の OS window を覆った。
- **plugin の画面を画像で受け取って描く。** CLAP・VST3 の UI は native の窓で、画像で渡す口が無い。
- **plugin の UI を別窓のままにする。** user の要件（タブで隠せること）を満たさない。

## 結果

- egui の物は plugin の画面の上に重ねて描けない。重なる間は plugin の画面が消える。
- pane より大きい画面はスクロールする。拡大縮小はしない。
- app を開き直しても plugin の UI の pane は戻らない。instance の番号が起動ごとに変わるため。
- OS window は題名で探すので、同じ plugin の UI を複数開いている間は題名に instance の番号を付けて区別する。
