-- A task that belongs to no project works in a folder made for it alone. That is kept as a project
-- too, so that all that goes by the project of an agent works there, but it is not listed as one
-- until the person makes it one.
ALTER TABLE projects ADD COLUMN for_task INTEGER NOT NULL DEFAULT 0 CHECK (for_task IN (0, 1));
