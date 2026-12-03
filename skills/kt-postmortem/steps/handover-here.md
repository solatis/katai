## Go on in this session

Reply to the owner with the message, which this reply posts for the first
time. Then run this command in the same turn, and follow what it prints:

```
python3 "{{merge_script}}" open --unit {{unit}}
```

From there the frame of the merge stage applies. The merge prints that text
above its first step, and every step of the merge rests on it. The rule of
this stage's frame that the stage "changes no tracked file, writes no rule
file, makes no commit, and posts nothing on GitHub" no longer applies, and
neither does the build stage's rule that it never merges, where this session
read it. The merge lands, closes and deletes what its steps name.
