# Task Management

## Task List

Click **Tasks** in left navigation bar to see all task list.

![Task List](images/task-list.png)

Task list shows:
- Task name
- Creation time
- Running status (In Progress / Archived)
- Search and filter functions

## Creating Tasks

### Method 1: Direct Creation

1. Click **New** button
2. Enter task name (recommended to use date prefix, e.g., `04-14-project-intro`)
3. Task automatically created and enters detail page

### Method 2: Via URL

Visit `/tasks/{task-name}`, if task doesn't exist it will be created automatically.

## Task Status

| Status | Description |
|--------|-------------|
| **In Progress** | Task is executing or has incomplete Runs |
| **Archived** | Task completed, no longer active |

### Archiving Tasks

Click **Archive** button on task card to mark task as completed.

After archiving:
- Task shows in gray in list
- Files still accessible
- Existing Run records unaffected

## Filtering Tasks

Task list supports filtering:

- **All**: Show all tasks
- **In Progress**: Only show active tasks
- **Archived**: Only show archived tasks

You can also use search box to search task names.

## Deleting Tasks

> ⚠️ Warning: Deleting task removes all related files and Run records, this cannot be undone.

Currently deleting tasks requires manually deleting the corresponding folder in workspace/tasks directory.

## Next Steps

- [Using Agents](agents) - Learn how to collaborate with agents
- [File Operations](files) - Learn how to browse and edit files