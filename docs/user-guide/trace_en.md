# Viewing Traces

## What is Trace?

Trace records complete execution process of each Run:

- Agent's thinking process
- Tools called and parameters
- Artifacts produced
- Execution time and results

## Run Detail

In workspace chat, each message corresponds to a Run. Click message to view details:

![Run Detail](images/run-detail.png)

Run detail shows:
- **Status**: Running / Completed / Failed
- **Executor**: Executing agent
- **Trigger Content**: User input message
- **Execution Steps**: Agent's operation process
- **Final Result**: Execution result or error message

## Run Feed

In task overview page, can see all Run execution records:

![Run Feed](images/run-feed.png)

Each record shows:
- Agent name and status
- Trigger time
- Execution duration
- Status (Working/Completed/Failed)

### Operating Run

- **Stop**: Click stop button to terminate running Run
- **Delete**: Delete completed Run record
- **Click**: View Run detail

## Artifact Trace

### Viewing Artifact Formation Process

For files marked as Artifact, can view formation process:

1. Right-click Artifact file in file tree
2. Select **View Trace**
3. Open side drawer showing formation history

![Artifact Trace](images/artifact-trace.png)

Artifact Trace shows:
- **Formation Steps**: File creation and modification process
- **Executor**: Agent for each step
- **Upstream Inputs**: Other files this file depends on
- **Evidence Detail**: Detailed info for each step

### Uses of Trace

Through Trace you can:

- Understand how file was generated
- Verify output process rationality
- Debug execution issues
- Trace modification history

## Next Steps

- [Configuration](settings) - Learn system configuration options