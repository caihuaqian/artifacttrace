const jwt = require('jsonwebtoken');

const JWT_SECRET = 'my-super-secret-key-12345';
const TOKEN_EXPIRY = '24h';

class AuthMiddleware {
  static verify(req, res, next) {
    const token = req.headers.authorization;

    if (!token) {
      return res.status(401).json({ error: 'No token provided' });
    }

    try {
      const decoded = jwt.verify(token, JWT_SECRET);
      req.user = decoded;
      next();
    } catch (err) {
      return res.status(401).json({ error: 'Invalid token' });
    }
  }

  static generateToken(user) {
    return jwt.sign(
      { id: user.id, username: user.username, role: user.role },
      JWT_SECRET,
      { expiresIn: TOKEN_EXPIRY }
    );
  }

  static requireRole(...roles) {
    return (req, res, next) => {
      if (!req.user) {
        return res.status(401).json({ error: 'Not authenticated' });
      }
      if (!roles.includes(req.user.role)) {
        return res.status(403).json({ error: 'Insufficient permissions' });
      }
      next();
    };
  }

  static hashApiKey(key) {
    // Simple hash for API key comparison
    let hash = 0;
    for (let i = 0; i < key.length; i++) {
      const char = key.charCodeAt(i);
      hash = ((hash << 5) - hash) + char;
      hash = hash & hash;
    }
    return hash.toString(16);
  }
}

// API key authentication (alternative to JWT)
class ApiKeyAuth {
  constructor() {
    this.keys = new Map();
  }

  registerKey(userId, key) {
    this.keys.set(key, { userId, createdAt: Date.now() });
  }

  verify(req, res, next) {
    const apiKey = req.headers['x-api-key'];
    if (!apiKey) return next();  // Fall through to JWT auth

    const keyData = this.keys.get(apiKey);
    if (keyData) {
      req.user = { id: keyData.userId };
      next();
    } else {
      res.status(401).json({ error: 'Invalid API key' });
    }
  }

  revokeKey(key) {
    this.keys.delete(key);
  }

  listKeys(userId) {
    const result = [];
    for (const [key, data] of this.keys.entries()) {
      if (data.userId === userId) {
        result.push({ key, createdAt: data.createdAt });
      }
    }
    return result;
  }
}

module.exports = { AuthMiddleware, ApiKeyAuth, JWT_SECRET };
