# Database scripts

Every change to the schema of the shared database is a SQL script in this folder, reviewed in a PR. This is the only way to change it: nobody alters tables by hand. The same PR updates [`docs/data-model.md`](../data-model.md).

## Why scripts and not an automatic tool

`dev` and `prod` share one database ([ADR 0007](../adr/0007-environments-mail-and-documents.md)), and the database team runs the scripts from Workbench or the command line with an account that can change the structure. The API account must not have that power, so the API never changes the schema when it starts and a deploy never does either: a deploy of `dev` must not be able to alter the `prod` tables. A migration library such as `sqlx migrate` would need exactly that power, so it is not used.

## Naming

`NNNN_short_description.sql`: four digits that grow by one, then what it does in lowercase words with underscores, for example `0001_add_message_sender_email.sql`. The number gives the order in which scripts are run. Take the next free one when you open the PR and renumber if another PR is merged first.

The three scripts that existed before this convention keep their name. They were already applied, in this order: `amason_dev_app_privileges.sql`, `amason_dev_rename_prefix.sql`, `amason_dev_department_permissions.sql`, `amason_dev_billing_permission.sql`.

## What a script contains

- A header that says what it does, why (issue number) and whether it can run more than once. Prefer scripts that can (`IF NOT EXISTS`, `IF EXISTS`).
- Table names with the `dev_` prefix, as in the existing scripts. The `prod` tables do not exist yet. When they are created, the database team promotes the scripts that `dev` proved with the prefix removed, in a PR of its own with the same review.
- A rollback note: how to undo it, or that it cannot be undone and a backup comes first.
- Never data of real people. Test data goes in its own script and says so.

## How and when a script runs

1. The PR with the script and the update of `data-model.md` is merged into `dev`.
2. The person in charge of the database makes a backup, runs the script on `dev_` with "stop on error" on, and writes the date in the issue.
3. Only then is the code that needs the change released. A script is written so that the old code keeps working until then (add before you remove).

A CI job comments, and labels the PR `needs-data-model`, if a script changes without `data-model.md`. It never blocks a merge.

## Baseline

`0000_baseline.sql` holds the structure of the shared database on December 17, 2026, before the numbered scripts: 60 tables, 17 views and 26 triggers, without rows. It rebuilds the database from nothing: run it in an empty database and then the numbered scripts in order. It is never run on the shared database, which already has all of it.

It is the output of `mysqldump --no-data --routines --triggers --skip-add-drop-table`, without the `DEFINER` clauses, the `AUTO_INCREMENT` counters and the names of the server and the database. Do not edit it when the schema changes: write a numbered script.
