# ADR 0081: 演奏パッドは左上の1個だけを先に作り、残りは UI thread で1個ずつ足す

- 状態: 採用。重い plugin を最後に回すことは暫定
- 決定者: user（実行から 200ms で弾けること、順番に弾けるようになってゆく形、左上はいつも Surge XT で2番目からはランダムにすること）。UI thread で1個ずつ足すこと、重い plugin を後に回すこと、前の pad を後で片付けることは AI の設計
- 関連: [ADR 0021](0021-patch-state-in-process.md)、[ADR 0022](0022-parameter-value-sweeps.md)、[ADR 0080](0080-samples-read-ahead-on-threads.md)

## 決定と理由

16 個の pad を全部作り終えるまでには 6 秒前後かかる。

- **snippet の実行の中で作るのは左上の1個だけにする。** 残りは `repl.tasks.every` の task が、1回に1個ずつ足す。間に入力を読むので、できた pad から弾ける。
- **作る処理は UI/control thread に残す。** 時間の大半は plugin の instance の生成と state の読み込みで、どちらも CLAP の決まりで UI/control thread でしか呼べない。別 thread へ移せる分は全体の約2%だった。
- **作るのが重い plugin は、snippet が `last` で名指しして最後に作る。** 1個を作る間は UI が止まる。Six Sines の約 3.3 秒を、ほかの全部が弾けるようになった後の1回に寄せる。
- **選び直したときは、新しい左上が弾けるようになってから前の pad を片付ける。** 片付けだけで 200ms を超える。

## 却下した案

- **全部の pad を別 thread で準備してから出す。** 上の約2%しか短くならない。
- **track 0 にある起動時の Surge XT を左上に借りる。** 一番早く鳴るが、演奏パッドが user の track の音色を変えることになる。自前の track でも 200ms に入った。
- **左上の plugin もランダムにする。** 読み込みの遅い plugin が当たると、200ms で鳴らない。

## 結果と制限

全部がそろうまでの時間は短くならない。pad を1個足すたびに UI が止まり、その間の入力は止まりの後に届く。Six Sines を作る間は、app 全体が約 3.3 秒反応しない。
