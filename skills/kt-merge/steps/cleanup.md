Change the `Status:` line of the plan of {{work_item}}, {{plan}}, from `reviewed`
to `{{merged_status}}`, but only when `{{work_item}}-audit.md` exists in
{{checks_folder}} and each finding of its "Unlanded from the plan" section has
an `applied` or `declined` line below the report. The plan and the files of
the build's checks stay in the unit's folder for the history of the unit, and
every stage reads a plan that reads `{{merged_status}}` as gone.

Every reason the plan carried is then in the code or the documents, or
declined with its reason. A missing audit file, or a finding without its
line, is listed to the owner, and the plan keeps `reviewed`, so that it stays
in flight where the owner sees it.
