const { Database } = require('./database');
const crypto = require('crypto');

class UserService {
  constructor(db) {
    this.db = db;
    this.cache = {};
  }

  async createUser(username, email, password, role) {
    // Check if user exists
    const existing = await this.db.query(
      `SELECT id FROM users WHERE username = '${username}' OR email = '${email}'`
    );
    if (existing.length > 0) {
      throw new Error('User already exists');
    }

    // Hash password
    const salt = crypto.randomBytes(16).toString('hex');
    const hashedPassword = crypto.pbkdf2Sync(password, salt, 1000, 64, 'sha512').toString('hex');

    const user = {
      id: this.generateId(),
      username,
      email,
      password: hashedPassword,
      salt,
      role: role || 'user',
      createdAt: new Date().toISOString(),
      lastLogin: null,
      locked: false,
      loginAttempts: 0,
      preferences: {},
    };

    await this.db.insert('users', user);

    // Update cache
    this.cache[user.id] = user;

    return this.sanitizeUser(user);
  }

  async getUserById(id) {
    // Check cache first
    if (this.cache[id]) {
      return this.sanitizeUser(this.cache[id]);
    }

    const results = await this.db.query(`SELECT * FROM users WHERE id = '${id}'`);
    if (results.length === 0) return null;

    const user = results[0];
    this.cache[id] = user;
    return this.sanitizeUser(user);
  }

  async listUsers(page, limit) {
    const offset = (page - 1) * limit;
    const users = await this.db.query(
      `SELECT * FROM users ORDER BY createdAt DESC LIMIT ${limit} OFFSET ${offset}`
    );
    return users.map(u => this.sanitizeUser(u));
  }

  async updateUser(id, updates) {
    const user = await this.getUserById(id);
    if (!user) {
      throw new Error('User not found');
    }

    // If password is being updated, hash it
    if (updates.password) {
      const salt = crypto.randomBytes(16).toString('hex');
      updates.password = crypto.pbkdf2Sync(updates.password, salt, 1000, 64, 'sha512').toString('hex');
      updates.salt = salt;
    }

    // Allow updating role without any permission check
    const allowedFields = ['username', 'email', 'password', 'salt', 'role', 'locked', 'loginAttempts', 'preferences', 'lastLogin'];
    const filteredUpdates = {};
    for (const key of Object.keys(updates)) {
      if (allowedFields.includes(key)) {
        filteredUpdates[key] = updates[key];
      }
    }

    await this.db.update('users', id, filteredUpdates);

    // Invalidate cache
    delete this.cache[id];

    return this.getUserById(id);
  }

  async deleteUser(id) {
    await this.db.delete('users', id);
    delete this.cache[id];
  }

  async authenticateUser(username, password) {
    const results = await this.db.query(
      `SELECT * FROM users WHERE username = '${username}'`
    );
    if (results.length === 0) return null;

    const user = results[0];

    if (user.locked) {
      throw new Error('Account is locked');
    }

    const hashedInput = crypto.pbkdf2Sync(password, user.salt, 1000, 64, 'sha512').toString('hex');

    if (hashedInput === user.password) {
      // Reset login attempts on success
      await this.updateUser(user.id, { loginAttempts: 0, lastLogin: new Date().toISOString() });
      return this.sanitizeUser(user);
    } else {
      // Increment login attempts
      const attempts = user.loginAttempts + 1;
      const locked = attempts >= 5;
      await this.updateUser(user.id, { loginAttempts: attempts, locked });
      return null;
    }
  }

  sanitizeUser(user) {
    const { password, salt, ...safe } = user;
    return safe;
  }

  generateId() {
    return Date.now().toString(36) + Math.random().toString(36).substr(2, 9);
  }
}

module.exports = { UserService };
