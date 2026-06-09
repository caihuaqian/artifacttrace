#!/bin/bash

# Initialize test workspace by loading .env.local and creating symlinks
# Usage: ./scripts/init-test-workspace.sh

set -e

# Get the script directory and project root
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"

# Load .env.local
ENV_FILE="$PROJECT_ROOT/.env.local"
if [ ! -f "$ENV_FILE" ]; then
    echo "Error: .env.local not found at $ENV_FILE"
    echo "Please create it from .env.example"
    exit 1
fi

# Source the environment file
set -a
source "$ENV_FILE"
set +a

# Validate required environment variables
if [ -z "$WORKSPACE_ROOT" ]; then
    echo "Error: WORKSPACE_ROOT is not set in .env.local"
    exit 1
fi

# Create workspace directory if it doesn't exist
if [ ! -d "$WORKSPACE_ROOT" ]; then
    echo "Creating workspace directory: $WORKSPACE_ROOT"
    mkdir -p "$WORKSPACE_ROOT"
fi

# Source template directory
TEMPLATE_DIR="$PROJECT_ROOT/templates/at-template"

# Create symlinks
echo "Creating symlinks in $WORKSPACE_ROOT..."

# agents symlink
ln -sf "$TEMPLATE_DIR/agents" "$WORKSPACE_ROOT/agents"
echo "  agents -> $TEMPLATE_DIR/agents"

# external_agents symlink
ln -sf "$TEMPLATE_DIR/external_agents" "$WORKSPACE_ROOT/external_agents"
echo "  external_agents -> $TEMPLATE_DIR/external_agents"

# templates symlink
ln -sf "$TEMPLATE_DIR/templates" "$WORKSPACE_ROOT/templates"
echo "  templates -> $TEMPLATE_DIR/templates"

echo ""
echo "Workspace initialized successfully!"
echo "Workspace root: $WORKSPACE_ROOT"
echo ""
ls -la "$WORKSPACE_ROOT"