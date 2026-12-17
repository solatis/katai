The stage cannot run here: {{reason}}.

Say so to the owner in one line, and do nothing else. `no repository of its
own` means that the session is in no repository, or that the repository is
the home folder. `no main checkout (bare)` means that the clone is bare, so
the local note has no place. `no GitHub origin` means that origin is on no
GitHub host: katai knows github.com and each host that `gh` is logged in
to. The repository state is what the step script read from git, GitHub and
katai's folders. A reason that opens with `repository state:` means that this
read itself failed.
