# ADR 0048: Event List の行は ClipPane で渡し、キーは pane に focus があるときだけ効かせる

- 状態: 採用
- 決定者: user（snippet の JS で指定した track の event list を builtin DLL の pane に出すこと。`j`/`k` で1行、`h`/`l` で1小節動くこと。event 行と拍子を `clips: true` の pane に渡す `ClipPane` に足し、新しい flag を作らないこと。DLL へは保存単位の tick をそのまま渡し、beat は app 側で換算すること。キーは pane に focus があるときだけ効くこと。キーは step sequencer と同じく `keybinds.toml` の event list の欄に置くこと）。tick の出どころと focus の持ち方は AI の設計
- 関連: [0007](0007-gui-extensions-as-dll.md)、[0032](0032-keybinds-in-repo-file.md)、[0037](0037-note-flow-extrapolates-playhead.md)、[0040](0040-pane-inputs-kept-by-place.md)

## 決定

- `ClipPane` に、選択 track の mute されていない MIDI clip の event（timeline 上の beat・clip 内の tick・UMP の words・note-on なら長さ）と、project の拍子を足す。track の選択・追従・JS からの指定は Note Flow と同じ仕組みを使う。
- beat は app の timeline 投影（`src/timeline/`）が、note と同じ式で求める。tick は既存の `getClipUmpEvents` の控え（`clip["midi"]`）から取り、投影の event と添字で組む。件数か words が食い違う clip では tick を出さない。DLL は tick から beat を換算しない。
- キーは `keybinds.toml` の `[event_list]` に置く。app が pane ごとの focus の id を `ClipPane.focus` で渡し、その id に focus がある frame だけ app がキーを取って、押された順の action 名を `ClipPane.keys` で DLL へ渡す（step sequencer と同じ形、[0052](0052-step-sequencer-layers.md)）。focus はクリックで取り、DLL が focus を持つ widget に矢印キーと `Escape` の focus lock を掛ける。

## 理由

event を別の flag（`events: bool`）で渡すと、track の選択と再生位置の外挿を Note Flow と二重に持つことになる。event を読む新しい経路を足すと、毎回読んでいる timeline の投影と別に UAPMD を読むことになる。投影の event と `getClipUmpEvents` は同じ clip で件数・順序・words が一致したので、添字で組めば読み取りは増えない。

キーを `keybinds.toml` に置くのは user の方針である（step sequencer のキーと揃える）。DLL がキーを直に読むと、user がキーを書き換えられず、`keybinds.toml` の重複検査も届かない。pane に focus がある間だけ効く範囲（`Scope::EventList`）を足し、他の pane の範囲とは同時に効かないものとして扱う。

## 却下した案

- DLL が clip ごとの tick resolution と tempo から beat を求める。換算を DLL ごとに持つことになり、app の note の beat とずれうる。
- キーを `keybinds.toml` に入れず、DLL が pane の focus を持つときだけ `input.events` から読む（以前の決定）。user がキーを `keybinds.toml` に揃える方針を出したので置き換えた。
- focus lock を掛けない。egui は `↑`・`←` で focus を別の widget へ移すので、pane が以後のキーを受けなくなる。
