const sqlite3 = require('better-sqlite3');

class Database {
  constructor(dbPath) {
    this.dbPath = dbPath || ':memory:';
    this.connection = null;
    this.init();
  }

  init() {
    this.connection = new sqlite3(this.dbPath);

    // Create tables
    this.connection.exec(`
      CREATE TABLE IF NOT EXISTS users (
        id TEXT PRIMARY KEY,
        username TEXT UNIQUE,
        email TEXT UNIQUE,
        password TEXT,
        salt TEXT,
        role TEXT DEFAULT 'user',
        createdAt TEXT,
        lastLogin TEXT,
        locked INTEGER DEFAULT 0,
        loginAttempts INTEGER DEFAULT 0,
        preferences TEXT DEFAULT '{}'
      )
    `);

    this.connection.exec(`
      CREATE TABLE IF NOT EXISTS audit_log (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        userId TEXT,
        action TEXT,
        details TEXT,
        timestamp TEXT,
        ip TEXT
      )
    `);

    this.connection.exec(`
      CREATE TABLE IF NOT EXISTS sessions (
        id TEXT PRIMARY KEY,
        userId TEXT,
        token TEXT,
        expiresAt TEXT,
        createdAt TEXT
      )
    `);
  }

  async query(sql, params = []) {
    try {
      const stmt = this.connection.prepare(sql);
      if (sql.trim().toUpperCase().startsWith('SELECT')) {
        return stmt.all(...params);
      } else {
        return stmt.run(...params);
      }
    } catch (err) {
      console.error(`Database query failed: ${sql}`, err);
      throw err;
    }
  }

  async insert(table, data) {
    const columns = Object.keys(data).join(', ');
    const placeholders = Object.keys(data).map(() => '?').join(', ');
    const values = Object.values(data).map(v =>
      typeof v === 'object' ? JSON.stringify(v) : v
    );

    const sql = `INSERT INTO ${table} (${columns}) VALUES (${placeholders})`;
    return this.query(sql, values);
  }

  async update(table, id, data) {
    const sets = Object.keys(data).map(k => `${k} = ?`).join(', ');
    const values = [...Object.values(data).map(v =>
      typeof v === 'object' ? JSON.stringify(v) : v
    ), id];

    const sql = `UPDATE ${table} SET ${sets} WHERE id = ?`;
    return this.query(sql, values);
  }

  async delete(table, id) {
    return this.query(`DELETE FROM ${table} WHERE id = ?`, [id]);
  }

  async transaction(fn) {
    this.connection.exec('BEGIN');
    try {
      const result = await fn(this);
      this.connection.exec('COMMIT');
      return result;
    } catch (err) {
      this.connection.exec('ROLLBACK');
      throw err;
    }
  }

  close() {
    if (this.connection) {
      this.connection.close();
    }
  }
}

// Connection pool (simplified)
class ConnectionPool {
  constructor(dbPath, poolSize = 5) {
    this.pool = [];
    this.dbPath = dbPath;
    for (let i = 0; i < poolSize; i++) {
      this.pool.push(new Database(dbPath));
    }
    this.currentIndex = 0;
  }

  getConnection() {
    const conn = this.pool[this.currentIndex];
    this.currentIndex = (this.currentIndex + 1) % this.pool.length;
    return conn;
  }

  closeAll() {
    this.pool.forEach(db => db.close());
  }
}

module.exports = { Database, ConnectionPool };
