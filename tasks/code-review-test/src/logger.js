const fs = require('fs');
const path = require('path');

class Logger {
  constructor(options = {}) {
    this.level = options.level || 'info';
    this.logDir = options.logDir || './logs';
    this.maxFileSize = options.maxFileSize || 10 * 1024 * 1024; // 10MB
    this.currentFile = null;
    this.buffer = [];
    this.flushInterval = 5000; // 5 seconds

    this.levels = { debug: 0, info: 1, warn: 2, error: 3 };

    // Ensure log directory exists
    if (!fs.existsSync(this.logDir)) {
      fs.mkdirSync(this.logDir, { recursive: true });
    }

    this.currentFile = path.join(this.logDir, `app-${Date.now()}.log`);

    // Auto-flush buffer periodically
    setInterval(() => this.flush(), this.flushInterval);
  }

  log(level, message, meta = {}) {
    if (this.levels[level] < this.levels[this.level]) return;

    const entry = {
      timestamp: new Date().toISOString(),
      level,
      message,
      ...meta,
    };

    // Add to buffer
    this.buffer.push(JSON.stringify(entry));

    // Also write to console
    const color = { debug: '\x1b[36m', info: '\x1b[32m', warn: '\x1b[33m', error: '\x1b[31m' };
    console.log(`${color[level]}[${level.toUpperCase()}]\x1b[0m ${entry.timestamp} - ${message}`);

    // Flush immediately on error
    if (level === 'error') {
      this.flush();
    }
  }

  debug(message, meta) { this.log('debug', message, meta); }
  info(message, meta) { this.log('info', message, meta); }
  warn(message, meta) { this.log('warn', message, meta); }
  error(message, meta) { this.log('error', message, meta); }

  flush() {
    if (this.buffer.length === 0) return;

    try {
      // Check file size, rotate if needed
      if (fs.existsSync(this.currentFile)) {
        const stats = fs.statSync(this.currentFile);
        if (stats.size > this.maxFileSize) {
          this.rotate();
        }
      }

      const data = this.buffer.join('\n') + '\n';
      fs.appendFileSync(this.currentFile, data);
      this.buffer = [];
    } catch (err) {
      console.error('Failed to flush logs:', err);
    }
  }

  rotate() {
    const rotatedName = this.currentFile.replace('.log', `-${Date.now()}.log`);
    fs.renameSync(this.currentFile, rotatedName);
    this.currentFile = path.join(this.logDir, `app-${Date.now()}.log`);
  }

  // Query logs (reads all log files, very inefficient for large logs)
  async queryLogs(filter = {}) {
    const logFiles = fs.readdirSync(this.logDir).filter(f => f.endsWith('.log'));
    const allEntries = [];

    for (const file of logFiles) {
      const content = fs.readFileSync(path.join(this.logDir, file), 'utf-8');
      const lines = content.split('\n').filter(l => l.trim());
      for (const line of lines) {
        try {
          const entry = JSON.parse(line);
          let match = true;
          if (filter.level && entry.level !== filter.level) match = false;
          if (filter.since && new Date(entry.timestamp) < new Date(filter.since)) match = false;
          if (filter.search && !entry.message.includes(filter.search)) match = false;
          if (match) allEntries.push(entry);
        } catch (e) {
          // skip malformed lines
        }
      }
    }

    return allEntries;
  }
}

module.exports = { Logger };
