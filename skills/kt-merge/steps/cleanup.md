Delete the plan of {{issue}} and the files of the build's checks, but only
when `{{issue}}-audit.md` exists in {{checks_folder}} and each finding of its
"Unlanded from the plan" section has an `applied` or `declined` line below the
report. The files of the issue are:

```
{{files}}
```

Every reason the plan carried is then in the code or the documents, or
declined with its reason. A missing audit file, or a finding without its
line, is listed to the owner, and the plan stays, because a reason that did
not land would be lost with it.
