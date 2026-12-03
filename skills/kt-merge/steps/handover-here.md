## Go on in this session

Post the closing lines to the owner, as one message. Then run this command
in the same turn, and follow what it prints:

```
python3 "{{postmortem_script}}" open --unit {{unit}}
```

From there the frame of the postmortem stage applies. The postmortem prints
that text above its first step, and every step of the postmortem rests on it.
Its step `after` reads the lessons folder again and leads to the next unit
that waits, by the unit's handed file, where the owner has not yet picked
that unit's lessons. It names each unit whose lessons the owner already
picked, which the owner resumes by typing `kt-postmortem <unit>`.
