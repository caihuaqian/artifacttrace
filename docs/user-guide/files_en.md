# File Operations

## File Tree Browser

In task detail page left side, you can see task file tree:

![File Tree](images/file-tree.png)

File tree shows:
- All task-related files and folders
- File type icons
- File size
- Artifact mark (star)

### Operating File Tree

- **Click folder**: Expand/collapse
- **Click file**: Open in right editor
- **Right-click file**: Show operation menu

## File Editing

### Opening Files

Click file in file tree, opens in right editor:

![File Editor](images/editor.png)

Editor features:
- **Multi-tab**: Open multiple files simultaneously
- **Syntax highlighting**: Support common file types
- **Auto-save prompt**: Shows prompt when unsaved
- **Shortcut**: Ctrl+S / Cmd+S to save

### Markdown Preview

For Markdown files, can switch preview mode:

- **Edit**: Show only editor
- **Preview**: Show only rendered result
- **Split**: Show both edit and preview

### Binary Files

Images, PDF and other binary files don't support editing, prompts when clicked.

## Creating and Deleting Files

### Right-Click Menu Operations

Right-click in file tree, you can:

- **New Folder**: Create new directory
- **New File**: Create new file
- **Delete**: Delete file or folder (cannot recover)
- **Mark as Artifact**: Mark file as important output

### Creating Files

1. Right-click target folder (or blank area)
2. Select **New File**
3. Enter file name
4. File automatically created and opened for editing

## Artifact Marking

### What is Artifact?

Artifact is task's important output, such as:

- Generated reports
- Analysis results
- Final code files

Files marked as Artifact:
- Show star icon
- Can view formation trace
- Visible in global artifacts page

### Marking Files

1. Right-click file
2. Select **Mark as Artifact**
3. File shows star

### Unmarking

1. Right-click marked file
2. Select **Unmark as Artifact**

## Next Steps

- [Viewing Traces](trace) - Learn how to view Artifact formation process