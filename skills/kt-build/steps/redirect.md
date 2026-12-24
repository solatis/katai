The owner's reply on the review of {{work_item}} does not approve it. Address
every point of it with further small commits on {{branch}}, and run the step
check of `{{standards}}/checks.md`, step 1, until it reports 0 findings.
There is no second attack. Then push, and the command below starts CI for the
head, restacks, and shows the head for review again. The watch of the
superseded head is reported as superseded, not waited for.

A point about the text of "How it works" needs no commit: the step `review`
rewrites that text for the new head.

A commit that answers no remark of the owner, such as a fix for red CI, gets
a review of its own, because the owner has not seen it.
