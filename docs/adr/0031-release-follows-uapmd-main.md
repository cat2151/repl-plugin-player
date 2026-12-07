# ADR 0031: Release の CI は uapmd の main を追い、版を固定しない

- 状態: 採用
- 決定者: user（Release の CI が uapmd の main を追い、版を固定しないこと。main が進んで落ちたら、そのとき user が対応すること）
- 関連: [0029](0029-uapmd-host-built-by-build-rs.md)（補修を含む UAPMD host の build）、[Release workflow](../../.github/workflows/release.yml)

## 決定

- Release の CI は、実行時に `atsushieno/uapmd` の `main` の commit を解決し、その commit をビルドとリリースノートで共用する。
- `UAPMD_VERIFIED_SHA` は build する版を決めない。手元で確かめた uapmd の commit を記録し、リリースノートに一致・不一致を出すためだけに使う。
- ローカル補修では、置換に必要なコード、その出現回数、前段の補修から受け取る生成ソースとの整合性を適用条件にする。補修箇所外の上流変更は生成ソースへ引き継ぐ。
- stb のリビジョンは UAPMD が宣言する版を使う。

## 理由

- user が uapmd の最新機能を取り込むことを優先した。落ちたときは user がそこで対応すればよい。
- ファイル全体のハッシュ照合は、補修が未確認のコードを上書きしないために採っていた。兄弟 repo の `cat-plugin-player` では、UAPMD の `d52361af` がリアルタイム処理要件の判定を追加した際、全体のハッシュが変わり、定期 Release が停止した。こちらでも同じ更新が CLAP と DAG の補修にハッシュの追加を要した。必要な置換は上流の判定とレンダリングのペーシングを引き継いだまま適用できるため、適用条件を置換箇所に絞る。
- host は当初、rtlog-cpp が取得する stb で `stb_sprintf.h` が移動した影響を避けるため、互換性のある版を先に宣言した。UAPMD 自身が rtlog-cpp の取得前に同じ版を宣言するようになったため、host の宣言を撤去し、上流が版を更新できるようにする。

## 却下した案

- **`UAPMD_VERIFIED_SHA` に固定して build する。** 上流が進んでも Release は落ちないが、uapmd の新しい修正が、誰かが版を上げるまで Release に入らない。
- **上流ファイル全体のハッシュを許可リストにする。** 補修箇所外の変更でも公開が止まり、置換内容が同じ場合にも許可リストの更新が要る。

## 結果

- 置換の前提が崩れた場合は補修名、対象、失敗条件、取得可能な上流リビジョン、補修の説明書を示して生成を止める。条件が一致した場合も、上流更新後は回帰を確認する。
- build が落ちると publish は走らないので、前の Release が残る（publish job は `needs: [resolve, build]`）。
- 適用失敗時は先に上流修正の有無を確認し、必要に応じて補修を更新または撤去する。手元で動作確認した版を `UAPMD_VERIFIED_SHA` に記録する。
