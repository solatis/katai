## Go on in this session

Post the closing lines to the owner, as one message. Then run this command
in the same turn, and follow what it prints:

```
python3 "{{postmortem_script}}" open --unit {{unit}}
```

From there the frame of the postmortem stage applies. The postmortem prints
that text above its first step, and every step of the postmortem rests on it.
Its step `after` leads to each other unit that this run handed.
