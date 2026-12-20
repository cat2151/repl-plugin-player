# ADR 0077: 名前で指した音色・effect は cat-plugin-player を起動せずに作り、音色フォルダは cmrt の設定から解決する

- 状態: 採用
- 決定者: user（音色の復元に `cat-plugin-player.exe` を使わず、crate を使って自分自身が機能を持つこと。browser のための exe はそのままにすること。instance を渡さない Floe・Dexed の `repl.patchState` を error にすること）。音色フォルダを cmrt の設定から解決すること、Surge XT Effects の表を取得して自分の cache に置くことは AI の提案
- 関連: [ADR 0021](0021-patch-state-in-process.md)、[ADR 0010](0010-player-download-on-demand.md)

## 決定と理由

browser 以外で exe を起動する口を全部なくす。「その機能のためだけに exe を呼ぶ」構造は user にも設計者にも認知負荷が高く、exe の無い PC では音色が鳴らない。

- **音色フォルダの表は、`cmrt_runtime::catalog_plugin_roots`（cmrt の設定だけを読む）と `cmrt_core::audio_effect::builtin_effect_plugins` から作る。** 起動時に別 thread で1回作って持ち、見つからないときだけ作り直す。設定を読むだけで約 3 ms なので、作り直しても UI は止まらない。`cmrt-runtime` は既に使っている cmrt の crate が依存しているので、build に増える crate は無い。
- **Airwindows Consolidated は、Shu と同じく template に合成する。** plugin は知らない名前を黙って無視するので、state に入れた名前を確かめる。
- **Surge XT Effects の表は、cat-plugin-player の保存した file が無いときだけ、公開の URL から別 thread で取得して自分の cache に置く。** cat-plugin-player の cache には書かない。表に無い preset は error にする。cat-plugin-player も同じ表しか引かず、無ければ error にする。
- **instance を渡さない口は、template で作る plugin なら新しい instance から template を取って作る。** 鳴っている instance の要る plugin（Floe・Dexed・JC303・Apricot・Altitude）は error にする。
- **CLAP でない plugin の音色はすぐ error にする。** cat-plugin-player も必ず error にするので、起動する意味が無い。

## 却下した案

- **音色フォルダを、読み込んだ音色の catalog から取り出す。** exe は要らなくなるが、最初の cell は catalog の読込を待ち、exe を呼ぶ形とほとんど変わらない（約 0.42 秒。設定から作ると約 0.03 秒）。
- **browser 用に常駐する cat-plugin-player に問い合わせる。** 起動の回数は減るが、exe が無い PC で鳴らない。browser を開かない user の流れでも常駐が要る。
- **cat-plugin-player を library crate にして依存する。** 今は binary だけの crate なので分割が要り、GUI と audio のコードまで入る。要る関数は cmrt の crate に既にある。
- **exe の呼び出しを残す。** 音色名を間違えた cell のたびに UI が約 1 秒止まる。

## 結果と制限

起動から最初の音色の cell が終わるまでは約 1.2 秒から約 0.8 秒に縮み、音色名を間違えた cell は、約 1 秒でなく約 0.01 秒で error を返す。

Surge XT Effects の表の取得は起動ごとに1回だけなので、cat-plugin-player の表も前に取得した表も無いまま取得に失敗すると、次の起動まで、その preset は error になる。

音色の一覧は cmrt の catalog、フォルダは cmrt の設定から来るので、設定の音色フォルダを足して plugin の基点が変わると、cmrt が catalog を作り直すまで、その plugin の音色は一覧の名前で見つからず error になる。cmrt の設定も catalog も無い PC では、既定の設定から作る表が、代わりに使う Surge XT の catalog と一致する。
