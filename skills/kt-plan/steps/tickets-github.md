No skill takes the tracker step, and the tracker evidence shows GitHub
issues:

```
{{tracker_evidence}}
```

Create the issue:

```
gh issue create -t "<title>" -b "<paragraph>" [-m "<milestone title>"]
```

The title is the seed report's, word for word. The body is one paragraph in
plain words: what the work item delivers and why, from the seed report's
Brief and Work items sections, plus one line `Depends on #<n>` for a stacked
work item.
`-m` names the milestone the seed report says the unit serves.
