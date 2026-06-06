#!/bin/bash
# Playwright MCP Setup Script
# Requires: Node.js 21+
# Usage: ./setup-playwright-mcp.sh

set -e

# Version of @playwright/mcp to use
PLAYWRIGHT_MCP_VERSION="latest"

# CDP endpoint port
CDP_PORT=9222

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

echo "=== Playwright MCP Setup ==="

# Check Node.js version
check_nodejs() {
    if ! command -v node &> /dev/null; then
        echo -e "${RED}Error: Node.js is not installed${NC}"
        echo "Please install Node.js 21+ first:"
        echo "  macOS: brew install node"
        echo "  Linux: curl -fsSL https://deb.nodesource.com/setup_21.x | sudo -E bash && sudo apt-get install -y nodejs"
        exit 1
    fi

    NODE_VERSION=$(node -v | sed 's/v//' | cut -d'.' -f1)
    if [ "$NODE_VERSION" -lt 21 ]; then
        echo -e "${YELLOW}Warning: Node.js version is $(node -v), recommended 21+${NC}"
    else
        echo -e "${GREEN}✓ Node.js $(node -v)${NC}"
    fi

    # npx comes with npm/Node.js
    if ! command -v npx &> /dev/null; then
        echo -e "${RED}Error: npx is not available${NC}"
        exit 1
    fi
    echo -e "${GREEN}✓ npx available${NC}"
}

# Check Chrome
check_chrome() {
    if [[ "$OSTYPE" == "darwin"* ]]; then
        # macOS
        CHROME_PATH="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
        if [ ! -f "$CHROME_PATH" ]; then
            echo -e "${YELLOW}Chrome not found at $CHROME_PATH${NC}"
            echo "Install with: brew install --cask google-chrome"
            read -p "Install Chrome now? (y/n) " -n 1 -r
            echo
            if [[ $REPLY =~ ^[Yy]$ ]]; then
                brew install --cask google-chrome
            else
                exit 1
            fi
        else
            echo -e "${GREEN}✓ Chrome installed${NC}"
        fi
    elif [[ "$OSTYPE" == "linux"* ]]; then
        # Linux
        if command -v google-chrome &> /dev/null; then
            echo -e "${GREEN}✓ Chrome installed${NC}"
        elif command -v chromium &> /dev/null; then
            CHROME_PATH="chromium"
            echo -e "${GREEN}✓ Chromium installed${NC}"
        else
            echo -e "${YELLOW}Chrome/Chromium not found${NC}"
            echo "Install with: sudo apt install chromium-browser or download from https://www.google.com/chrome"
            exit 1
        fi
    else
        echo -e "${RED}Unsupported OS: $OSTYPE${NC}"
        exit 1
    fi
}

# Start Chrome with CDP
start_chrome_cdp() {
    echo "Starting Chrome with remote debugging on port $CDP_PORT..."

    # Kill existing Chrome CDP process if running
    pkill -f "remote-debugging-port=$CDP_PORT" || true

    # Wait a moment for cleanup
    sleep 1

    if [[ "$OSTYPE" == "darwin"* ]]; then
        # macOS - start in background
        "$CHROME_PATH" --remote-debugging-port=$CDP_PORT --user-data-dir="/tmp/chrome-cdp-profile" &
    elif [[ "$OSTYPE" == "linux"* ]]; then
        # Linux - start in background
        if command -v google-chrome &> /dev/null; then
            google-chrome --remote-debugging-port=$CDP_PORT --user-data-dir="/tmp/chrome-cdp-profile" &
        else
            chromium --remote-debugging-port=$CDP_PORT --user-data-dir="/tmp/chrome-cdp-profile" &
        fi
    fi

    # Wait for Chrome to start
    echo "Waiting for Chrome CDP endpoint..."
    for i in {1..10}; do
        if curl -s "http://127.0.0.1:$CDP_PORT/json/version" > /dev/null 2>&1; then
            echo -e "${GREEN}✓ Chrome CDP ready on port $CDP_PORT${NC}"
            return 0
        fi
        sleep 1
    done

    echo -e "${RED}Error: Chrome CDP endpoint not responding${NC}"
    exit 1
}

# Install and run playwright/mcp
run_playwright_mcp() {
    echo "Running @playwright/mcp@$PLAYWRIGHT_MCP_VERSION..."

    # npx will automatically download and run the package
    # We can pre-cache it by running once
    echo "Downloading/caching @playwright/mcp..."
    npx --yes @playwright/mcp@$PLAYWRIGHT_MCP_VERSION --help || true

    echo ""
    echo -e "${GREEN}=== Setup Complete ===${NC}"
    echo ""
    echo "To use Playwright MCP:"
    echo "  npx @playwright/mcp@$PLAYWRIGHT_MCP_VERSION --cdp-endpoint http://127.0.0.1:$CDP_PORT"
    echo ""
    echo "To stop Chrome CDP:"
    echo "  pkill -f 'remote-debugging-port=$CDP_PORT'"
    echo ""
    echo "Press Ctrl+C to stop the MCP server and Chrome..."

    # Run the actual MCP command
    npx @playwright/mcp@$PLAYWRIGHT_MCP_VERSION --cdp-endpoint http://127.0.0.1:$CDP_PORT
}

# Cleanup on exit
cleanup() {
    echo "Cleaning up..."
    pkill -f "remote-debugging-port=$CDP_PORT" || true
}

trap cleanup EXIT

# Main flow
check_nodejs
check_chrome
start_chrome_cdp
run_playwright_mcp