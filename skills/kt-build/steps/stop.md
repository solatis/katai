The build stage cannot run here: {{reason}}

Say so to the owner in one line, and do nothing else. A reason that opens with
`repository state:` means that the step script's read of git, GitHub and
katai's folders itself failed, as in `repository state: unknown (...)`. Where
the reason is such a read that failed, or a fetch that failed, the owner
decides whether to type `kt-build` again. Otherwise the owner decides what
comes next.
