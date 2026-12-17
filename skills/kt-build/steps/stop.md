The build stage cannot run here: {{reason}}

Say so to the owner in one line, and do nothing else. A reason that opens with
`repository state:` means that the step script's read of git, GitHub and
katai's folders itself failed, as in `repository state: unknown (...)`. A
reason that opens with `the fetch failed` means that `git fetch` of origin
failed. Where the reason is one of these two, the owner decides whether to
type `kt-build` again. Otherwise the owner decides what comes next.
