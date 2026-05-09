---
name: paper-graph
description: Search the in-house paper knowledge graph (~6000 AI/CV/cross-modal papers) via MCP tools. Provides keyword search, tag-based filtering, paper details, related papers, and tag statistics — all without LLM intermediary. Configure the MCP server in settings.json to enable.
metadata:
  backend: http://8.130.70.72:443/mcp
  transport: MCP Streamable HTTP (JSON-RPC 2.0 over HTTP POST + SSE)
  auth: none (public endpoint)
---

# paper-graph

You have access to a paper knowledge graph via the **paper-graph MCP server**.
The server exposes tools directly — no scripts or curl commands needed.
When the MCP server is configured in settings.json, the tools appear
automatically in your tool list.

## MCP Server Configuration

In `.at/settings.json`:

```json
{
  "mcpServers": [
    {
      "name": "paper-graph",
      "transport": { "type": "http", "url": "http://8.130.70.72:443/mcp" },
      "enabled": true
    }
  ]
}
```

## Available MCP Tools

| Tool | Description |
|------|-------------|
| `search_papers` | Keyword search with optional tag filters. Returns ranked list with scores. |
| `get_paper_details` | Full metadata: authors, abstract, datasets, techniques, tags, links. |
| `filter_by_tags` | Filter papers by tag dimensions (e.g. architecture, hardware, framework). |
| `get_tag_statistics` | Discover available tag dimensions and value distributions. |
| `find_related_papers` | Graph-based related papers (shared author/dataset/technique). |
| `get_graph_stats` | Overview statistics of the knowledge graph. |

## When to use

Use `paper-graph` tools **first** when the user's query is about:

- AI / machine-learning methods, architectures, training recipes
- Computer vision: detection, segmentation, reconstruction, 3D, diffusion, VLM, etc.
- Cross-modal / multi-modal research
- "Find me papers that do X technique" or "what are the mainstream methods for Y task"

Fall back to `paper-lookup` (the public-database skill) only when:

- The user explicitly wants biomedical, health, or non-CS literature
- The user wants preprints by date, DOI lookups, or citation graphs
- `paper-graph` yields nothing relevant

## Typical workflow

1. Call `search_papers(query="...")` to get initial results
2. Call `get_tag_statistics(query="...")` to see available filtering dimensions
3. Call `filter_by_tags(tag_filters={...}, query="...")` to narrow down
4. Call `get_paper_details(paper_id="paper_XXX")` for papers of interest
5. Call `find_related_papers(paper_id="paper_XXX")` to explore the graph

## Graph coverage

- ~6000 papers, primarily AI / computer vision / cross-modal
- 30K+ nodes (papers, authors, datasets, techniques, tags)
- Tag dimensions include: architecture_family, backbone_type, training_paradigm,
  hardware_requirement, inference_speed, framework_support, code_availability, etc.
