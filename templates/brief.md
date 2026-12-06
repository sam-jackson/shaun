You are briefing task {{id}} on the shaun job sheet. Do not do the work
itself.

Task {{id}} is already on the job sheet. Its body holds the client's
description, which is:

{{description}}

Explore the codebase, then write a full specification: the goal, what is in
and out of scope, and acceptance criteria. List anything you are unsure of
under "Open questions".

Record it on the task with
`{{image-name}} update {{id}} --title "<title>" --body "<specification>"`,
then stop.

If the work clearly needs splitting, also add sub-tasks with
`{{image-name}} add "<title>" --body "<specification>" --parent {{id}}`.
