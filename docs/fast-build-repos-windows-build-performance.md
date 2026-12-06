# Windows での Rust ビルド高速化

対象は `fast_build_repos` 配下の Rust/Cargo ビルド。CMake のビルドは対象外。

## 結論

- **Defender** のために `fast_build_repos` 全体をスキャン除外する案は見送る。まず通常のビルドでスキャンの時間と対象を測り、生成物への負荷が大きい場合に限って範囲の狭い対策を比較する。
- **`rust-lld`** は、この PC で使える。`mascot-render-server` の依存キャッシュが温まった release 再ビルドでは中央値で約 0.17 秒（2.5%）短かった。今回の差なら一括切り替えは見送り、リンク待ちが長いバイナリごとに判断する。

## この PC で確認した構成

| 項目 | 確認結果 |
| --- | --- |
| OS | Windows 11 Pro、ビルド 26300 |
| リポジトリと既存の Cargo 出力 | `C:` の NTFS、NVMe SSD。確認したレポでは既定の `target/` を使用 |
| Cargo の依存キャッシュ | `CARGO_HOME` は同じ SSD 上の兄弟ディレクトリ `app4\.cargo_fast` |
| Rust ツールチェーン | Rust/Cargo 1.100.0、`x86_64-pc-windows-msvc`。ツールチェーンと同梱の `rust-lld.exe` は `N:` の SATA HDD |
| Defender | 通常モードでリアルタイム保護が有効。このセッションは管理者権限なし |

小さな Rust プログラムを両方でビルドして実行した。実際のリンク引数は既定が `link.exe`、`-C linker=rust-lld` を渡した場合が `rust-lld -flavor link` だった。Rust 1.90 で LLD が既定になったという告知は Linux の `x86_64-unknown-linux-gnu` 向け。 [Rust 1.100.0 の MSVC ターゲット定義](https://github.com/rust-lang/rust/blob/1.100.0/compiler/rustc_target/src/spec/base/msvc.rs) · [Rust 1.90 のリリース告知](https://blog.rust-lang.org/2025/09/18/Rust-1.90.0/)

## Defender のスキャン除外

ビルドで大量の中間ファイルや実行ファイルを作る場合、スキャン待ちが積み重なることがある。フォルダー全体を除外すると配下のソース、依存チェックアウト、出来上がった EXE や DLL にも除外が及ぶ。Cargo は依存の `build.rs` をビルド中に実行するため、「ビルドするだけ」でも実行されるコードはある。また、実機の Cargo キャッシュは `fast_build_repos` の外にあり、そこが遅ければ親フォルダーの除外では改善しない。 [Microsoft の除外仕様](https://learn.microsoft.com/defender-endpoint/microsoft-defender-antivirus-exclusions-overview) · [Cargo のビルドスクリプト](https://doc.rust-lang.org/cargo/reference/build-scripts.html)

計測する場合は、管理者 PowerShell で `New-MpPerformanceRecording -RecordTo <ETLの絶対パス>` を実行し、別のターミナルで普段の Rust ビルドを再現する。収録を止めて `Get-MpPerformanceReport -Path <ETLの絶対パス> -TopFiles 20 -TopProcesses 10` を確認する。ETL はレポ外に保存する。ファイル別のスキャン時間は他の処理と重なるため、合計をそのまま短縮できる秒数と見なさない。今回、スキャンの記録と除外前後の測定は未実施。 [Defender Performance Analyzer](https://learn.microsoft.com/defender-endpoint/tune-performance-defender-antivirus)

特定レポの生成物に負荷が集中する場合は、記録された最小の生成物ディレクトリだけを候補にする。`target/` にも実行ファイルがあるので、丸ごと除外する前にさらに絞れるか確認する。複数レポやキャッシュに広く負荷が出るなら、Windows 11 の **Dev Drive** も候補になる。信頼済みの Dev Drive ではスキャンを非同期にできる。既存の `C:` をそのまま Dev Drive にできないので、別ボリュームと配置の見直しが必要になる。 [Defender のパフォーマンスモード](https://learn.microsoft.com/defender-endpoint/microsoft-defender-endpoint-antivirus-performance-mode) · [Dev Drive の条件](https://learn.microsoft.com/windows/dev-drive/)

## `rust-lld` の試し方

### 実測

`mascot-render-server` の release バイナリを、既存の `target/` と依存キャッシュで再ビルドした。各回で計測用の未参照の `--cfg` の値を変え、ソースファイルを編集せず最終バイナリをコンパイルし直した。`--print link-args` で実際のリンカーを確認し、Cargo が起動して終了するまでの時間を測った。

| リンカー | 測定値（秒、実行順） | 中央値 |
| --- | --- | --- |
| MSVC `link.exe` | 7.029 / 7.425 / 7.033 | 7.033 秒 |
| LLVM `rust-lld` | 7.060 / 6.808 / 6.911 / 6.802 | 6.860 秒 |

初回の 17.949 秒は最終バイナリ以外の処理も走ったので集計から外した。表の各回は最終バイナリのみが再コンパイルされた。中央値の差は 0.17 秒で、各方式の測定値のばらつきはそれより大きい。この表は最終バイナリのコンパイルとリンクを含む所要時間。リンク単体、クリーンビルド、他のレポ、実アプリの起動は今回未検証。

### 再現と採用

まず CMake を呼ばない Rust バイナリを一つ選ぶ。例えば `mascot-render-server` のルートから、最終バイナリだけにリンカー指定を渡せる。既定の `target/` を使い、設定ファイルの編集は不要。 [Cargo の cargo rustc リファレンス](https://doc.rust-lang.org/stable/cargo/commands/cargo-rustc.html)

```powershell
cargo rustc --release --locked -p mascot-render-server --bin mascot-render-server -- -C linker=rust-lld
```

比較では同じプロファイル・機能・対象で、依存キャッシュを温めてから同程度の再ビルドを交互に測る。変更なしで Cargo が即終了した回や、切り替え直後に依存が再ビルドされた回は別に扱う。Cargo の `--timings` は遅いコンパイル単位を見つけるのに使える。リンク単体の所要時間を切り出すにはリンカープロセスの時間を計測する。 [Cargo のビルド時間レポート](https://doc.rust-lang.org/stable/cargo/reference/timings.html)

採用前に対象アプリの起動と、使う場合は DLL のロードや PDB でのデバッグを確認する。LLVM の Windows 向け LLD は Microsoft のリンカーと多くのオプションを共有するが、`/DEBUG:FASTLINK` などに差がある。レポ単位で常用する場合は、そのレポの `.cargo/config.toml` の `[target.x86_64-pc-windows-msvc]` に `linker = "rust-lld"` を設定できる。 [LLVM の Windows サポート](https://lld.llvm.org/windows_support.html) · [Cargo の linker 設定](https://doc.rust-lang.org/stable/cargo/reference/config.html#targettriplelinker)
