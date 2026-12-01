Cut the branch of {{issue}} from origin's base as the fetch of `open` left it,
so a stale local base does not matter:

```
git switch --no-track -c {{branch}} {{base}}
```
