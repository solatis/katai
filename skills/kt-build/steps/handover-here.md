## Go on in this session

Reply to the owner with the build-stage message, which the step `message`
wrote and which this reply posts for the first time. Then run this command
in the same turn, and follow what it prints:

```
python3 "{{merge_script}}" open --unit {{unit}}
```

From there the frame of the merge stage applies. The merge prints that text
above its first step, and every step of the merge rests on it. The build
stage's rule that it never merges no longer applies.
